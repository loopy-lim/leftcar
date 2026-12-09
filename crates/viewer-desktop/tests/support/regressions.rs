use super::*;

const CFG: &[u8] = b"CFG\0\0\0\x01\x67\0\0\0\x01\x68";
const CF2: &[u8] = b"CF2\x02\0\0\0\x01\x40\0\0\0\x01\x42\0\0\0\x01\x44";

#[test]
fn hevc_config_explains_teardown_before_first_frame() {
    let f = Fixture::launch(
        Network::Healthy,
        Box::new(NeedsConfig(CountingDecoder::default())),
    );
    f.media.send(CF2);
    f.media.until(|p| p.starts_with(b"LCI1") && p[8] == 5);
    f.media.until(|p| p == b"BYE");
    f.until(|e| matches!(e, ViewerEvent::Terminated{reason} if reason.contains("HEVC") && reason.contains("H.264")));
    f.server.join().unwrap();
}

struct NeedsConfig(CountingDecoder);
impl FrameDecoder for NeedsConfig {
    fn supports(&self, codec: VideoCodec) -> bool {
        codec == VideoCodec::H264
    }
    fn decode(
        &mut self,
        au: &AccessUnit,
        cfg: Option<&DecoderConfig>,
    ) -> Result<Vec<DecodedFrame>, String> {
        if cfg.is_none() {
            return Err("dsNoParamSets".into());
        }
        self.0.decode(au, cfg)
    }
    fn flush(&mut self) {}
}
#[test]
fn lost_config_recovers_with_fresh_parameter_sets_and_keyframe() {
    let f = Fixture::launch(
        Network::Healthy,
        Box::new(NeedsConfig(CountingDecoder::default())),
    );
    f.media.fragment(1, 0, 1, IDR);
    f.until(|e| matches!(e,ViewerEvent::Stats(s) if s.decoder_drops > 0));
    f.media.until(|p| p == b"IDR");
    f.media.fragment(2, 0, 1, IDR);
    f.media.send(CFG);
    f.media.fragment(3, 0, 1, &[0, 0, 1, 0x41, 0x42]);
    f.media.fragment(4, 0, 1, IDR);
    f.until(|e| matches!(e, ViewerEvent::Frame(v) if v.pts_us==4000));
    f.stop();
}
#[test]
fn unread_events_leave_feedback_heartbeat_and_teardown_live() {
    let f = Fixture::start();
    thread::scope(|scope| {
        let media = &f.media;
        let observer = scope.spawn(move || {
            let mut counts = (0, 0);
            loop {
                let p = media.until(|_| true);
                counts.0 += usize::from(p.starts_with(b"LCF1"));
                counts.1 += usize::from(p == b"LCK1");
                if p == b"BYE" {
                    return counts;
                }
            }
        });
        let start = Instant::now();
        let mut id = 0;
        while start.elapsed() < Duration::from_millis(2150) {
            f.media.fragment(id, 0, 1, IDR);
            f.media.send(&[b'L', b'C', b'S', b'1', (id % 2) as u8]);
            id += 1;
            thread::sleep(Duration::from_millis(10));
        }
        f.h.send(ViewerCommand::StopStream).unwrap();
        let stopping = Instant::now();
        let (feedback, heartbeat) = observer.join().unwrap();
        assert!(stopping.elapsed() < Duration::from_millis(800));
        assert!(
            feedback >= 3 && heartbeat >= 3,
            "feedback={feedback} heartbeat={heartbeat}"
        );
        f.server.join().unwrap();
    });
}
#[test]
fn reproof_changes_peer_restarts_sequence_and_rejects_old_peer() {
    let mut f = Fixture::start();
    f.media.fragment(123, 0, 1, IDR);
    f.until(|e| matches!(e,ViewerEvent::Frame(v) if v.pts_us==123000));
    let release = |f: &Fixture| {
        f.h.send(ViewerCommand::SendInput(InputEvent::ReleaseAll))
            .unwrap();
        f.media.until(|p| p.starts_with(b"LCI1") && p[8] == 5)[4..8].to_vec()
    };
    let first = release(&f);
    let new = UdpSocket::bind("127.0.0.1:0").unwrap();
    new.set_read_timeout(Some(Duration::from_millis(100)))
        .unwrap();
    let old = std::mem::replace(&mut f.media.socket, new);
    f.media.send = DatagramSealer::new(media_keys(&f.media.key).s2c);
    let nonce = b"LCH1fresh-port-proof";
    let sealed = f.media.send.seal(nonce).unwrap();
    f.media.socket.send_to(&sealed, f.media.viewer).unwrap();
    f.media.until(|p| p == nonce);
    old.send_to(&sealed, f.media.viewer).unwrap();
    old.send_to(&f.media.send.seal(b"LCS1\x01").unwrap(), f.media.viewer)
        .unwrap();
    let current = std::mem::replace(&mut f.media.socket, old);
    f.media.fragment(124, 0, 1, IDR);
    f.media.socket = current;
    f.media.fragment(123, 0, 1, IDR);
    f.until(|e| {
        assert!(!matches!(
            e,
            ViewerEvent::AccessUnit(AccessUnit { pts_us: 124000, .. })
        ));
        assert!(!matches!(e, ViewerEvent::InputStatus { enabled: true }));
        matches!(e,ViewerEvent::Frame(v) if v.pts_us==123000)
    });
    assert_eq!(release(&f), first);
    f.stop();
}
#[test]
fn final_paste_retry_ack_after_a_media_packet_preserves_the_tail() {
    use leftcar_viewer::input_protocol as wire;
    let f = Fixture::launch(
        Network::ControlGranted,
        Box::new(CountingDecoder::default()),
    );
    f.media.send(b"LCS1\x01");
    f.until(|e| matches!(e, ViewerEvent::InputStatus { enabled: true }));
    f.h.send(ViewerCommand::SendInput(InputEvent::Text(format!(
        "{}tail",
        "a".repeat(400)
    ))))
    .unwrap();
    let input = |p: &[u8]| p.starts_with(b"LCI1");
    let mut clock = wire::InputScheduler::new(30);
    clock.push(wire::InputEvent::Text {
        text: "a".repeat(400),
    });
    let mut first = Vec::new();
    for tick in 0.. {
        if clock.next_ready(tick * 1_000_000).unwrap().event == wire::InputEvent::ReleaseAll {
            break;
        }
        first = f.media.until(input);
        assert_eq!(first[8], 6);
    }
    f.media.fragment(1, 0, 1, IDR);
    let mut last = 0;
    assert!(f.media.ack_reliable(&first, &mut last));
    let tail = f.media.until(input);
    assert!(tail.ends_with(b"tail"), "expected paste tail, got {tail:?}");
    assert!(
        f.media.ack_reliable(&tail, &mut last),
        "Host rejected tail sequence {:?} after {last}",
        &tail[4..8]
    );
    f.h.send(ViewerCommand::StopStream).unwrap();
    f.until(|e| {
        assert!(!matches!(e, ViewerEvent::InputDropped { .. }));
        matches!(e, ViewerEvent::Terminated { reason } if reason == "stopped")
    });
    f.server.join().unwrap();
}

#[test]
fn exhausted_utf8_paste_reports_once_and_discards_its_tail() {
    let f = Fixture::launch(
        Network::ControlGranted,
        Box::new(CountingDecoder::default()),
    );
    f.media.send(b"LCS1\x01");
    f.until(|e| matches!(e, ViewerEvent::InputStatus { enabled: true }));
    f.h.send(ViewerCommand::SendInput(InputEvent::Text(
        "한🙂".repeat(200),
    )))
    .unwrap();
    let mut first = None;
    let mut retries = 0;
    let release = loop {
        let p = f.media.until(|p| p.starts_with(b"LCI1"));
        if p[8] == 5 {
            break p;
        }
        assert_eq!(p[8], 6);
        assert_eq!(&p, first.get_or_insert_with(|| p.clone()));
        retries += 1;
    };
    assert!(retries > 1);
    let next_release = f
        .media
        .until(|p| p.starts_with(b"LCI1") && p[4..8] != release[4..8]);
    assert_eq!(next_release[8], 5);
    let mut last = 0;
    assert!(f.media.ack_reliable(&next_release, &mut last));
    f.h.send(ViewerCommand::SendInput(InputEvent::Scroll { h: 1, v: 2 }))
        .unwrap();
    let next = f.media.until(|p| p.starts_with(b"LCI1") && p[8] != 5);
    assert_eq!(next[8], 3, "text escaped after retry exhaustion");
    assert!(f.media.ack_reliable(&next, &mut last));
    f.h.send(ViewerCommand::StopStream).unwrap();
    let mut losses = Vec::new();
    let mut total = 0;
    loop {
        match f.h.events.recv_timeout(Duration::from_secs(3)).unwrap() {
            ViewerEvent::InputDropped { count } => losses.push(count),
            ViewerEvent::Stats(s) => total = s.reliable_input_drops,
            ViewerEvent::Terminated { reason } => {
                assert_eq!(reason, "stopped");
                break;
            }
            ViewerEvent::Error(e) => panic!("{e}"),
            _ => {}
        }
    }
    assert_eq!(losses, [4]);
    assert_eq!(total, 4);
    f.server.join().unwrap();
}

#[test]
fn hevc_capable_decoder_receives_cf2_and_keyframe() {
    let f = Fixture::start();
    f.media.send(CF2);
    let until = Instant::now() + Duration::from_secs(2);
    loop {
        if matches!(f.h.try_recv_event(), Ok(ViewerEvent::DecoderConfig(c)) if c.codec == VideoCodec::Hevc)
        {
            break;
        }
        assert!(Instant::now() < until, "polling missed decoder config");
        thread::yield_now();
    }
    f.media.fragment(1, 0, 1, b"\0\0\0\x01\x26\x01\x80");
    f.until(|e| matches!(e,ViewerEvent::Frame(v) if v.pts_us==1000));
    f.stop();
}
#[test]
fn release_control_reports_disabled_without_stopping_frames() {
    let f = Fixture::launch(
        Network::ControlGranted,
        Box::new(CountingDecoder::default()),
    );
    f.media.send(b"LCS1\x01");
    f.until(|e| matches!(e, ViewerEvent::InputStatus { enabled: true }));
    f.h.send(ViewerCommand::ReleaseControl).unwrap();
    f.until(|e| matches!(e, ViewerEvent::InputStatus { enabled: false }));
    f.media.fragment(7, 0, 1, IDR);
    f.until(|e| matches!(e, ViewerEvent::Frame(v) if v.pts_us == 7000));
    f.stop();
}

#[test]
fn rejected_foreign_release_reports_error_without_stopping_frames() {
    let f = Fixture::launch(
        Network::ForeignRelease,
        Box::new(CountingDecoder::default()),
    );
    f.h.send(ViewerCommand::ReleaseControl).unwrap();
    loop {
        match f.h.events.recv_timeout(Duration::from_secs(3)).unwrap() {
            ViewerEvent::Error(error) => {
                assert!(error.to_string().contains("no such session"));
                break;
            }
            ViewerEvent::Terminated { reason } => panic!("unexpected termination: {reason}"),
            _ => {}
        }
    }
    f.media.fragment(9, 0, 1, IDR);
    f.until(|e| matches!(e, ViewerEvent::Frame(v) if v.pts_us == 9000));
    f.stop();
}

#[test]
fn transient_status_loss_reconnects_while_udp_survives() {
    let f = Fixture::launch(Network::StatusLost, Box::new(CountingDecoder::default()));
    f.until(|e| matches!(e, ViewerEvent::InputStatus { enabled: false }));
    f.media.fragment(1, 0, 1, IDR);
    f.until(|e| matches!(e, ViewerEvent::Frame(_)));
    f.stop();
}
#[test]
fn unauthorized_status_clears_origin_credential_and_terminates() {
    let f = Fixture::launch(Network::Unauthorized, Box::new(CountingDecoder::default()));
    loop {
        if let ViewerEvent::Terminated { reason } =
            f.h.events.recv_timeout(Duration::from_secs(4)).unwrap()
        {
            assert!(reason.contains("unauthorized"), "{reason}");
            break;
        }
    }
    let store = fs::read_to_string(f._dir.0.join("credentials.json")).unwrap();
    assert!(!store.contains("test-device"));
    f.server.join().unwrap();
}
#[test]
fn lost_start_reply_rolls_back_proved_udp_and_stops_only_matching_session() {
    let f = Fixture::launch(Network::StartLost, Box::new(CountingDecoder::default()));
    f.media.until(|p| p == b"BYE");
    loop {
        if matches!(
            f.h.events.recv_timeout(Duration::from_secs(4)).unwrap(),
            ViewerEvent::Error(_)
        ) {
            break;
        }
    }
    f.server.join().unwrap();
}
#[test]
fn stop_retries_exhausted_lost_start_cleanup() {
    let f = Fixture::launch(
        Network::StartLostStopLost,
        Box::new(CountingDecoder::default()),
    );
    let e = f.h.events.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(
        matches!(e, ViewerEvent::Error(e) if e.to_string().contains("session cleanup attempt 3"))
    );
    f.h.send(ViewerCommand::StopStream).unwrap();
    f.until(|e| matches!(e, ViewerEvent::Terminated {reason} if reason == "stopped"));
    f.stopped
        .try_recv()
        .expect("terminated without confirming stop");
    f.server.join().unwrap();
}

#[test]
fn bad_start_reconnects_and_reports_then_retries_failed_stop() {
    let f = Fixture::launch(Network::BadStart, Box::new(CountingDecoder::default()));
    let mut errors = Vec::new();
    for _ in 0..2 {
        if let ViewerEvent::Error(e) = f.h.events.recv_timeout(Duration::from_secs(3)).unwrap() {
            errors.push(e.to_string());
        }
    }
    assert!(
        errors.iter().any(|e| e.contains("injected stop failure")),
        "{errors:?}"
    );
    assert!(
        errors.iter().any(|e| e.contains("invalid type")),
        "{errors:?}"
    );
    f.server.join().unwrap();
}

#[test]
fn saved_stop_does_not_stop_same_port_at_different_ip() {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let d = Temp::new();
    let ports = EnginePorts::open(&d.0).unwrap();
    ports
        .core
        .store
        .set(
            &format!("desktop.active.127.0.0.1:{port}"),
            json!({"session":42,"port":5555,"viewerAddr":"127.0.0.1:5555"}).to_string(),
        )
        .unwrap();
    let server = thread::spawn(move || {
        let (mut stream, _) = l.accept().unwrap();
        for line in BufReader::new(stream.try_clone().unwrap()).lines() {
            let v: Value = serde_json::from_str(&line.unwrap()).unwrap();
            match v["command"].as_str().unwrap() {
                "getCatalog" => reply(&mut stream, json!({"displays":[]})),
                "getStatus" => reply(
                    &mut stream,
                    json!({"sessions":[{"session":42,"viewerAddr":"127.0.0.2:5555"}]}),
                ),
                "stopStream" => {
                    reply(&mut stream, json!({}));
                    return true;
                }
                other => panic!("unexpected command {other}"),
            }
        }
        false
    });
    let h = DesktopViewer::start(
        EngineOptions {
            target: HostTarget {
                host: "127.0.0.1".into(),
                port,
            },
            decoder: None,
        },
        ports,
    );
    h.send(ViewerCommand::Connect).unwrap();
    assert!(matches!(
        h.events.recv_timeout(Duration::from_secs(2)).unwrap(),
        ViewerEvent::Catalog(_)
    ));
    h.send(ViewerCommand::StopStream).unwrap();
    assert!(matches!(
        h.events.recv_timeout(Duration::from_secs(2)).unwrap(),
        ViewerEvent::Terminated { .. }
    ));
    drop(h);
    assert!(!server.join().unwrap(), "stopped another viewer");
}

struct HeldDecoder {
    entered: mpsc::Sender<(i64, u64)>,
    resume: mpsc::Receiver<()>,
}
impl FrameDecoder for HeldDecoder {
    fn flush(&mut self) {}
    fn decode(
        &mut self,
        au: &AccessUnit,
        cfg: Option<&DecoderConfig>,
    ) -> Result<Vec<DecodedFrame>, String> {
        self.entered.send((au.pts_us, au.generation)).unwrap();
        self.resume.recv_timeout(Duration::from_secs(3)).unwrap();
        CountingDecoder::default().decode(au, cfg)
    }
}
fn late_frame(reproof: bool) {
    let (entered, wait) = mpsc::channel();
    let (resume, release) = mpsc::channel();
    let f = Fixture::launch(
        Network::Healthy,
        Box::new(HeldDecoder {
            entered,
            resume: release,
        }),
    );
    f.media.send(CFG);
    let ViewerEvent::DecoderConfig(first) = f.until(|e| matches!(e, ViewerEvent::DecoderConfig(_)))
    else {
        unreachable!()
    };
    f.media.fragment(1, 0, 1, IDR);
    assert_eq!(
        wait.recv_timeout(Duration::from_secs(2)).unwrap(),
        (1000, first.generation)
    );
    f.media.send(CFG);
    f.media.fragment(2, 0, 1, IDR);
    f.until(|e| {
        assert!(!matches!(e, ViewerEvent::DecoderConfig(_)), "duplicate config advanced generation");
        matches!(e, ViewerEvent::AccessUnit(a) if a.pts_us == 2000 && a.generation == first.generation)
    });
    if reproof {
        let nonce = b"LCH1in-flight-reproof";
        f.media.send(nonce);
        f.media.until(|p| p == nonce);
        f.until(|e| matches!(e, ViewerEvent::InputStatus { enabled: false }));
    } else {
        f.media.send(b"CFG\0\0\0\x01\x67\0\0\0\x02\x68\x01");
        f.until(
            |e| matches!(e, ViewerEvent::DecoderConfig(c) if c.generation == first.generation+1),
        );
    }
    resume.send(()).unwrap();
    f.media.fragment(3, 0, 1, IDR);
    assert_eq!(
        wait.recv_timeout(Duration::from_secs(2)).unwrap(),
        (3000, first.generation + 1)
    );
    f.media.send(b"LCS1\x01");
    f.until(|e| {
        assert!(!matches!(e, ViewerEvent::Frame(_)), "published stale frame");
        matches!(e, ViewerEvent::InputStatus { enabled: true })
    });
    resume.send(()).unwrap();
    f.until(|e| matches!(e, ViewerEvent::Frame(f) if f.pts_us==3000 && f.generation == first.generation+1));
    f.stop();
}
#[test]
fn changed_config_discards_in_flight_decode() {
    late_frame(false);
}
#[test]
fn accepted_reproof_discards_in_flight_decode() {
    late_frame(true);
}

#[test]
fn normal_stop_resets_decoder_before_restart() {
    struct Recorder(mpsc::Sender<bool>, bool);
    impl FrameDecoder for Recorder {
        fn flush(&mut self) {
            self.0.send(self.1).unwrap();
            self.1 = false;
        }
        fn decode(
            &mut self,
            au: &AccessUnit,
            cfg: Option<&DecoderConfig>,
        ) -> Result<Vec<DecodedFrame>, String> {
            self.1 = true;
            CountingDecoder::default().decode(au, cfg)
        }
    }
    let (tx, rx) = mpsc::channel();
    let mut f = Fixture::launch(Network::Restart, Box::new(Recorder(tx, false)));
    f.media.fragment(1, 0, 1, IDR);
    f.until(|e| matches!(e, ViewerEvent::Frame(_)));
    f.h.send(ViewerCommand::StopStream).unwrap();
    f.until(|e| matches!(e, ViewerEvent::Terminated {reason} if reason == "stopped"));
    assert_eq!(rx.try_iter().collect::<Vec<_>>(), [false, true]);
    f.h.send(ViewerCommand::StartStream {
        source: SourceSelector::Index(0),
        width: 256,
        height: 128,
        fps: 30,
    })
    .unwrap();
    f.until(|e| matches!(e, ViewerEvent::StreamStarted { .. }));
    f.media = f.next_media.recv_timeout(Duration::from_secs(2)).unwrap();
    f.media.fragment(1, 0, 1, IDR);
    f.until(|e| matches!(e, ViewerEvent::Frame(_)));
    assert!(!rx.try_recv().unwrap());
    f.stop();
}

#[test]
fn stalled_ack_backpressures_text_chunks_without_release() {
    let f = Fixture::launch(
        Network::ControlGranted,
        Box::new(CountingDecoder::default()),
    );
    f.media.send(b"LCS1\x01");
    f.until(|e| matches!(e, ViewerEvent::InputStatus { enabled: true }));
    let send = |text| f.h.send(ViewerCommand::SendInput(InputEvent::Text(text)));
    send("first".into()).unwrap();
    let packet = f.media.until(|p| p.starts_with(b"LCI1"));
    assert_eq!(packet[8], 6);
    assert!(send("x".repeat(400 * 257)).is_err());
    for x in 0..5 {
        assert_eq!(send("y".repeat(400 * 64)).is_ok(), x == 0);
        f.h.send(ViewerCommand::SendInput(InputEvent::PointerMove {
            x,
            y: 0,
            buttons: 0,
        }))
        .unwrap();
        f.media.until(|p| {
            if !p.starts_with(b"LCI1") {
                return false;
            }
            assert_ne!(p[8], 5, "released accepted input");
            p[8] == 1
        });
    }
    let retry = f.media.until(|p| p.starts_with(b"LCI1"));
    assert_eq!(retry, packet);
    f.media
        .send(&[b"LCA1".as_slice(), &packet[4..8], &[1]].concat());
    let mut previous = packet;
    for _ in 0..64 {
        let next = f
            .media
            .until(|p| p.starts_with(b"LCI1") && p[4..8] != previous[4..8]);
        assert_eq!(next[8], 6);
        assert_eq!(&next[10..], &[b'y'; 400]);
        f.media
            .send(&[b"LCA1".as_slice(), &next[4..8], &[1]].concat());
        previous = next;
    }
    f.stop();
}

struct BrokenReset(mpsc::Sender<()>, bool);
impl FrameDecoder for BrokenReset {
    fn flush(&mut self) {}
    fn reset_checked(&mut self) -> Result<(), DecodeFailure> {
        let message = if std::mem::replace(&mut self.1, true) {
            "decoder teardown failure"
        } else {
            "decoder init: injected library failure"
        };
        Err(DecodeFailure::Fatal(message.into()))
    }
    fn decode(
        &mut self,
        _: &AccessUnit,
        _: Option<&DecoderConfig>,
    ) -> Result<Vec<DecodedFrame>, String> {
        self.0.send(()).unwrap();
        Ok(vec![])
    }
}
#[test]
fn fatal_reset_stops_before_decode_and_preserves_reason() {
    let (tx, rx) = mpsc::channel();
    let f = Fixture::launch(Network::Healthy, Box::new(BrokenReset(tx, false)));
    f.media.send(CFG);
    f.media.fragment(1, 0, 1, IDR);
    f.media.fragment(2, 0, 1, IDR);
    let event = f.until(|e| matches!(e, ViewerEvent::Terminated { .. }));
    assert!(rx.try_recv().is_err(), "fed AU despite failed reset");
    assert!(
        matches!(event,ViewerEvent::Terminated{reason} if reason.contains("decoder init: injected library failure"))
    );
    f.server.join().unwrap();
}

#[test]
fn malformed_catalog_returns_error_without_losing_worker() {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let d = Temp::new();
    let h = DesktopViewer::start(
        EngineOptions {
            target: HostTarget {
                host: "127.0.0.1".into(),
                port,
            },
            decoder: None,
        },
        EnginePorts::open(&d.0).unwrap(),
    );
    for v in [json!([]), json!("x"), json!(17)] {
        h.send(ViewerCommand::Connect).unwrap();
        let (mut s, _) = l.accept().unwrap();
        let mut requests = BufReader::new(s.try_clone().unwrap())
            .lines()
            .map(|line| serde_json::from_str::<Value>(&line.unwrap()).unwrap()["command"].clone());
        assert_eq!(requests.next().unwrap(), "getStatus");
        reply(&mut s, json!({"sessions":[]}));
        assert_eq!(requests.next().unwrap(), "getCatalog");
        reply(&mut s, v);
        assert!(matches!(
            h.events.recv_timeout(Duration::from_secs(2)),
            Ok(ViewerEvent::Error(_))
        ));
    }
}
