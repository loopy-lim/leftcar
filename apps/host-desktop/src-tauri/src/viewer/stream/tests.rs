use super::*;
#[test]
fn opening_control_and_closing_one_display_preserve_its_sibling() {
    let live = || Arc::new(Mutex::new(Live::new()));
    let sessions = Mutex::new(BTreeMap::from([
        ("viewer-stream-1".into(), live()),
        ("viewer-stream-2".into(), live()),
    ]));
    let first = lookup(&sessions, "viewer-stream-1").unwrap();
    let second = lookup(&sessions, "viewer-stream-2").unwrap();
    let mut first = first.lock().unwrap();
    first.actual = Some([640, 360, 60]);
    assert_eq!(first.phase, Phase::Connecting);
    assert_eq!(first.terminate(), Phase::Failed);
    first.access.enabled = true;
    assert!(first.first_frame());
    assert_eq!(first.phase, Phase::Controlling);
    assert!(first.access.request_capture(true, Some((1, true))));
    assert!(first.access.capture(true));
    assert!(!first.first_frame());
    assert_eq!(first.terminate(), Phase::Ended);
    sessions.lock().unwrap().remove("viewer-stream-1");
    assert!(lookup(&sessions, "viewer-stream-1").is_err());
    assert_eq!(second.lock().unwrap().phase, Phase::Connecting);
    assert!(!second.lock().unwrap().access.capture(true));
}
#[test]
fn pending_approval_can_be_requested_again_only_after_the_deadline() {
    let mut live = Live::new();
    let start = Instant::now();
    live.phase = Phase::PendingControl;
    live.approval_deadline = Some(start + Duration::from_secs(60));
    assert!(!live.expire_control(start + Duration::from_secs(59)));
    assert!(live.expire_control(start + Duration::from_secs(60)));
    assert_eq!(live.phase, Phase::ViewOnly);
    assert_eq!(live.reason.as_deref(), Some("control request expired"));
    assert!(!live.expire_control(start + Duration::from_secs(61)));
}
#[test]
fn release_error_reports_failure_and_requires_a_new_picture_click() {
    let mut s = Live::new();
    s.phase = Phase::Controlling;
    s.releasing = true;
    let e = s.command_error("command.not_found".into()).unwrap();
    assert_eq!(
        e,
        json!({"kind":"control","action":"release","state":"failed","message":"command.not_found"})
    );
    assert_eq!(s.phase, Phase::Controlling);
    assert!(!s.releasing && !s.access.captured);
    assert!(!s.access.capture(true));
    assert!(s.access.request_capture(true, Some((1, true))));
    assert!(!s.access.captured);
    assert!(s.access.capture(true));
}
#[test]
fn pending_control_is_not_rejected_by_a_resize_error() {
    let mut s = Live::new();
    s.phase = Phase::PendingControl;
    s.reconfiguring = true;
    assert_eq!(
        s.command_error("resize failed".into()).unwrap()["kind"],
        "diagnostic"
    );
    assert_eq!(s.phase, Phase::PendingControl);
    assert!(s.input_status(false));
    assert_eq!(s.phase, Phase::ViewOnly);
    assert_eq!(s.reason.as_deref(), Some("control rejected"));
}
#[test]
fn host_commands_and_native_titles_follow_the_window_identity() {
    for cmd in [
        "set_language",
        "set_view_settings",
        "begin_pairing",
        "virtual_display_create",
        "get_status",
    ] {
        assert!(!caller_allowed("viewer-stream-1", cmd));
        assert!(!caller_allowed("viewer-hub", cmd));
        assert!(caller_allowed("main", cmd));
        assert_eq!(caller_allowed("indicator", cmd), cmd == "get_status");
        assert_eq!(caller_allowed("pairing", cmd), cmd == "begin_pairing");
    }
    assert!(caller_allowed("viewer-stream-1", "viewer_set_capture"));
    for command in [
        "approve_pending_pairing",
        "cancel_pairing",
        "list_paired_device_state",
        "unikit_dispatch",
    ] {
        assert!(caller_allowed("pairing", command));
        assert!(!caller_allowed("unknown", command));
    }
    assert!(!caller_allowed("pairing", "viewer_set_capture"));
    assert_eq!(
        unikit_dispatch("normalizePairingCode".into(), json!({"code":" 001234 "})).unwrap(),
        json!({"digits":"001234"})
    );
    assert_eq!(
        unikit_dispatch(
            "normalizePairingCode".into(),
            json!({"code":"１２３４５６"})
        )
        .unwrap()["digits"],
        Value::Null
    );
    assert!(unikit_dispatch("addNumbers".into(), json!({"a":1,"b":2})).is_err());
    use crate::settings::HostLanguage::*;
    assert_eq!(native_title(Ko, None), "Leftcar 뷰어");
    assert_eq!(
        native_title(En, Some(("Mac", "Retina"))),
        "Mac · Retina — Leftcar Viewer"
    );
}
#[test]
fn viewer_events_belong_to_the_subscribed_session() {
    let first = Session::Hub(Arc::default());
    let second = Session::Hub(Arc::default());
    let (sender, receiver) = std::sync::mpsc::channel();
    let subscribe = |session: &Session, name| {
        let sender = sender.clone();
        session
            .events()
            .unwrap()
            .subscribe(Channel::new(move |body| {
                sender
                    .send((name, body.deserialize::<Value>().unwrap()))
                    .unwrap();
                Ok(())
            }));
    };
    subscribe(&first, "first");
    subscribe(&second, "second");
    first.events().unwrap().send(json!("first session"));
    subscribe(&first, "reloaded");
    second.events().unwrap().send(json!("second session"));
    first.events().unwrap().send(json!("after reload"));
    assert_eq!(
        receiver.try_iter().collect::<Vec<_>>(),
        [
            ("first", json!("first session")),
            ("second", json!("second session")),
            ("reloaded", json!("after reload")),
        ]
    );
}
#[test]
fn explicit_overrides_win_over_later_dashboard_defaults() {
    let mut l = Layout::new(60, ViewScale::Fit, false);
    l.defaults(ViewScale::Native, true);
    assert_eq!(l.scale_mode, ViewScale::Native);
    assert!(l.diagnostics);
    l.scale_override = true;
    l.diagnostics_override = Some(false);
    l.defaults(ViewScale::Fit, true);
    assert_eq!(l.scale_mode, ViewScale::Native);
    assert!(!l.diagnostics);
    assert_eq!(
        preferences(l)["overrides"],
        json!({"scale":true,"diagnostics":true})
    );
}
