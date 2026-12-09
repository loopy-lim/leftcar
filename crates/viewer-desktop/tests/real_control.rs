#![cfg(not(target_os = "android"))]

use std::time::{Duration, Instant};
use viewer_desktop::*;

fn wait_for(h: &DesktopViewerHandle, predicate: impl Fn(&ViewerEvent) -> bool) -> ViewerEvent {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let event = h
            .events
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .unwrap();
        match event {
            ViewerEvent::Error(error) => panic!("{error}"),
            _ if predicate(&event) => return event,
            ViewerEvent::Terminated { reason } => panic!("{reason}"),
            _ => {}
        }
    }
}

fn start_isolated_stream() -> DesktopViewerHandle {
    let ports = EnginePorts::open(
        std::env::var_os("LEFTCAR_SMOKE_STATE_DIR").expect("supply isolated viewer state"),
    )
    .unwrap();
    let target = ports.last_target().unwrap().unwrap();
    assert_eq!(target.host, "127.0.0.1");
    assert_ne!(target.port, 7777);
    let h = DesktopViewer::start(
        EngineOptions {
            target,
            decoder: Some(Box::new(viewer_decoder::OpenH264Decoder::open().unwrap())),
        },
        ports,
    );
    h.send(ViewerCommand::Connect).unwrap();
    wait_for(&h, |e| matches!(e, ViewerEvent::Catalog(_)));
    h.send(ViewerCommand::StartStream {
        source: SourceSelector::Index(0),
        width: 1280,
        height: 720,
        fps: 30,
    })
    .unwrap();
    let started = wait_for(&h, |e| matches!(e, ViewerEvent::StreamStarted { .. }));
    println!("{started:?}");
    h
}

#[test]
#[ignore = "requires a paired isolated Host with a 1920×1080 or larger display"]
fn reconfigure_isolated_host_keeps_decoding() {
    let h = start_isolated_stream();
    wait_for(
        &h,
        |e| matches!(e, ViewerEvent::Frame(f) if (f.width, f.height) == (1280,720)),
    );
    h.send(ViewerCommand::Reconfigure {
        width: 1920,
        height: 1080,
        fps: 60,
    })
    .unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut confirmed = false;
    let mut config = None;
    let mut frames = 0;
    while !confirmed || frames < 2 {
        match h
            .events
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .unwrap()
        {
            event @ ViewerEvent::Reconfigured {
                width: 1920,
                height: 1080,
                fps: 60,
                ..
            } => {
                println!("{event:?}");
                confirmed = true;
            }
            ViewerEvent::DecoderConfig(c) => {
                if let Some((w, h)) = c
                    .sps
                    .as_deref()
                    .and_then(viewer_decoder::parse_sps_dimensions)
                {
                    println!("SPS={w}x{h}");
                    config = ((w, h) == (1920, 1080)).then_some(c.generation);
                }
            }
            ViewerEvent::Frame(f)
                if (f.width, f.height) == (1920, 1080) && Some(f.generation) == config =>
            {
                frames += 1;
                if frames <= 2 {
                    println!(
                        "frame {frames}: {}x{}, pts_us={}",
                        f.width, f.height, f.pts_us
                    );
                }
            }
            e @ (ViewerEvent::Terminated { .. }
            | ViewerEvent::Error(_)
            | ViewerEvent::Reconfigured { .. }) => panic!("unexpected: {e:?}"),
            _ => (),
        }
    }
    h.send(ViewerCommand::StopStream).unwrap();
    let ended = wait_for(
        &h,
        |e| matches!(e, ViewerEvent::Terminated { reason } if reason == "stopped"),
    );
    println!("{ended:?}");
}

#[test]
#[ignore = "requires a paired isolated Host and operator to lock then approve the session"]
fn operator_grant_then_viewer_release_keeps_decoding() {
    let h = start_isolated_stream();
    wait_for(&h, |e| {
        matches!(e, ViewerEvent::InputStatus { enabled: false })
    });
    h.send(ViewerCommand::RequestControl).unwrap();
    let granted = wait_for(&h, |e| {
        matches!(e, ViewerEvent::InputStatus { enabled: true })
    });
    println!("after RequestControl: {granted:?}");
    h.send(ViewerCommand::ReleaseControl).unwrap();
    let released = wait_for(&h, |e| {
        matches!(e, ViewerEvent::InputStatus { enabled: false })
    });
    println!("after ReleaseControl: {released:?}");
    if let ViewerEvent::Frame(f) = wait_for(&h, |e| matches!(e, ViewerEvent::Frame(_))) {
        println!(
            "frame after release: {}x{}, pts_us={}",
            f.width, f.height, f.pts_us
        );
    }
    h.send(ViewerCommand::StopStream).unwrap();
    wait_for(
        &h,
        |e| matches!(e, ViewerEvent::Terminated {reason} if reason == "stopped"),
    );
}
