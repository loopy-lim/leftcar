use super::*;

pub(super) fn request() -> ViewerCommand {
    ViewerCommand::Reconfigure {
        width: 1920,
        height: 1080,
        fps: 60,
    }
}

fn negotiated(e: &ViewerEvent) -> bool {
    matches!(
        e,
        ViewerEvent::Reconfigured {
            session: 42,
            width: 1600,
            height: 900,
            fps: 50
        }
    )
}

fn args(quality: &str) -> Value {
    json!({"session":42,"width":1920,"height":1080,"fps":60,"qualityState":quality})
}

fn finish(f: Fixture) -> Vec<Value> {
    f.h.send(ViewerCommand::StopStream).unwrap();
    f.until(|e| matches!(e, ViewerEvent::Terminated { reason } if reason == "stopped"));
    f.server.join().unwrap();
    f.reconfigurations.into_iter().collect()
}

#[test]
fn reconfigure_sends_exact_request_once_and_reports_negotiated_shape() {
    let f = Fixture::start();
    f.h.send(request()).unwrap();
    f.until(negotiated);
    assert_eq!(finish(f), [args("native")]);
}

#[test]
fn reconfigure_retains_quality_from_start_and_accepted_replies() {
    for (mode, initial) in [
        (Network::Healthy, "native"),
        (Network::FallbackQuality, "fallback"),
    ] {
        let f = Fixture::launch(mode, Box::new(CountingDecoder::default()));
        for _ in 0..2 {
            f.h.send(request()).unwrap();
            f.until(negotiated);
        }
        assert_eq!(finish(f), [args(initial), args("fallback")]);
    }
}

fn next_media(f: &Fixture) -> ViewerEvent {
    f.until(|e| {
        matches!(
            e,
            ViewerEvent::DecoderConfig(_) | ViewerEvent::AccessUnit(_) | ViewerEvent::Frame(_)
        )
    })
}

#[test]
fn reconfigure_keeps_generation_ordering_across_the_new_config() {
    let f = Fixture::start();
    f.media.send(b"CFG\0\0\0\x01\x67\0\0\0\x01\x68");
    let ViewerEvent::DecoderConfig(first) = next_media(&f) else {
        panic!("expected first CFG")
    };
    f.media.fragment(1, 0, 1, IDR);
    assert!(
        matches!(next_media(&f), ViewerEvent::AccessUnit(a) if a.generation == first.generation)
    );
    assert!(matches!(next_media(&f), ViewerEvent::Frame(v) if v.generation == first.generation));
    f.h.send(request()).unwrap();
    f.until(negotiated);
    f.media.send(b"CFG\0\0\0\x02\x67\x02\0\0\0\x01\x68");
    f.media.fragment(2, 0, 1, IDR);
    let next = first.generation + 1;
    assert!(matches!(next_media(&f), ViewerEvent::DecoderConfig(c) if c.generation == next));
    assert!(
        matches!(next_media(&f), ViewerEvent::AccessUnit(a) if a.generation == next && a.keyframe && a.pts_us == 2000)
    );
    assert!(
        matches!(next_media(&f), ViewerEvent::Frame(v) if v.generation == next && v.pts_us == 2000)
    );
    f.stop();
}

#[test]
fn reconfigure_rejection_preserves_running_decoder() {
    let f = Fixture::launch(
        Network::ReconfigureRejected,
        Box::new(CountingDecoder::default()),
    );
    f.media.fragment(1, 0, 1, IDR);
    let ViewerEvent::Frame(first) = f.until(|e| matches!(e, ViewerEvent::Frame(_))) else {
        unreachable!()
    };
    f.h.send(request()).unwrap();
    loop {
        match f.h.events.recv_timeout(Duration::from_secs(2)).unwrap() {
            ViewerEvent::Error(EngineError::Control(e)) => {
                assert!(e.to_string().contains("unsupported shape"));
                break;
            }
            ViewerEvent::Stats(_) | ViewerEvent::InputStatus { .. } => (),
            other => panic!("unexpected event: {other:?}"),
        }
    }
    f.media.fragment(2, 0, 1, &[0, 0, 1, 0x41, 42]);
    f.until(|e| matches!(e, ViewerEvent::Frame(v) if v.pts_us == 2000 && v.generation == first.generation));
    assert_eq!(finish(f), [args("native")]);
}

#[test]
fn reconfigure_is_ignored_before_start_and_after_stop() {
    let f = Fixture::launch(
        Network::ReconfigureIdle,
        Box::new(CountingDecoder::default()),
    );
    for _ in 0..2 {
        f.h.send(ViewerCommand::StopStream).unwrap();
        f.until(|e| {
            assert!(!matches!(e, ViewerEvent::Reconfigured { .. }));
            matches!(e, ViewerEvent::Terminated { reason } if reason == "stopped")
        });
        f.h.send(request()).unwrap();
    }
    f.server.join().unwrap();
    assert!(f.reconfigurations.into_iter().next().is_none());
}

#[test]
fn reconfigure_validates_dimensions_and_fps_before_sending() {
    let f = Fixture::start();
    for (width, height, fps) in [
        (0, 2, 1),
        (2, 0, 1),
        (3, 2, 1),
        (2, 3, 1),
        (8194, 2, 1),
        (2, 8194, 1),
        (2, 2, 0),
        (2, 2, 91),
    ] {
        f.h.send(ViewerCommand::Reconfigure { width, height, fps })
            .unwrap();
        loop {
            match f.h.events.recv_timeout(Duration::from_secs(2)).unwrap() {
                ViewerEvent::Error(EngineError::State(msg)) => {
                    assert!(msg.contains("shape"));
                    break;
                }
                ViewerEvent::Stats(_) | ViewerEvent::InputStatus { .. } => (),
                other => panic!("unexpected event: {other:?}"),
            }
        }
    }
    for (width, height, fps) in [(2, 8192, 90), (8192, 2, 1)] {
        f.h.send(ViewerCommand::Reconfigure { width, height, fps })
            .unwrap();
        f.until(negotiated);
    }
    assert_eq!(finish(f).len(), 2);
}
