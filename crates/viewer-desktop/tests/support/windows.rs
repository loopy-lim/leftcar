use super::*;
use std::sync::{Arc, Barrier, Mutex};

fn event(h: &DesktopViewerHandle, want: impl Fn(&ViewerEvent) -> bool) -> ViewerEvent {
    let end = Instant::now() + Duration::from_secs(4);
    loop {
        let e = h
            .events
            .recv_timeout(end.saturating_duration_since(Instant::now()))
            .unwrap();
        assert!(!matches!(e, ViewerEvent::Error(_)), "{e:?}");
        if want(&e) {
            return e;
        }
    }
}

#[test]
fn paired_windows_stream_interleaved_frames_and_stop_only_their_sessions() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let target = HostTarget {
        host: "127.0.0.1".into(),
        port: listener.local_addr().unwrap().port(),
    };
    let (media_tx, rx) = mpsc::channel();
    let sessions = Arc::new(Mutex::new([None; 2]));
    let registry = sessions.clone();
    let (first_started, after_first) = mpsc::channel();
    let after_first = Mutex::new(after_first);
    let host = thread::spawn(move || {
        let token = "b".repeat(64);
        let (mut pair, _) = listener.accept().unwrap();
        let line = BufReader::new(&pair).lines().next().unwrap().unwrap();
        let request: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(request["command"], "pair");
        reply(&mut pair, json!({"token":token}));
        drop(pair);
        thread::scope(|s| {
            for _ in 0..2 {
                let (mut stream, _) = listener.accept().unwrap();
                let (sessions, tx, token) = (registry.clone(), media_tx.clone(), &token);
                let after_first = &after_first;
                s.spawn(move || {
                    let mut mine = None;
                    for line in BufReader::new(stream.try_clone().unwrap()).lines() {
                        let v: Value = serde_json::from_str(&line.unwrap()).unwrap();
                        assert_eq!(v["token"].as_str(), Some(token.as_str()));
                        match v["command"].as_str().unwrap() {
                            "getCatalog" => reply(&mut stream, json!({"displays":[{"index":0,"name":"Left"},{"index":1,"name":"Right"}]})),
                            "startStream" => {
                                let i = v["args"]["sourceIndex"].as_u64().unwrap() as usize;
                                let media = HostMedia::prove(&v["args"]);
                                sessions.lock().unwrap()[i] = Some(media.viewer);
                                mine = Some(i);
                                if i == 1 { after_first.lock().unwrap().recv_timeout(Duration::from_secs(3)).unwrap(); }
                                reply(&mut stream, json!({"session":i+1}));
                                tx.send((i, media)).unwrap();
                            }
                            "getStatus" => {
                                let rows: Vec<_> = sessions.lock().unwrap().iter().enumerate().filter_map(|(i, addr)| addr.map(|a| json!({"session":i+1,"viewerAddr":a}))).collect();
                                reply(&mut stream, json!({"sessions":rows}));
                            }
                            "stopStream" => {
                                let i = mine.take().expect("idle engine stopped its sibling");
                                assert_eq!(v["args"]["session"], i+1);
                                sessions.lock().unwrap()[i].take().unwrap();
                                reply(&mut stream, json!({}));
                            }
                            other => panic!("unexpected {other}"),
                        }
                    }
                    assert!(mine.is_none());
                });
            }
        });
    });
    let dir = Temp::new();
    let (_occupied, range) = nearby_udp_ports();
    let udp_ports = ViewerUdpPorts::try_from(range).unwrap();
    let open = || {
        DesktopViewer::start(
            EngineOptions {
                target: target.clone(),
                decoder: Some(Box::new(CountingDecoder::default())),
            },
            EnginePorts::open(&dir.0).unwrap().with_udp_ports(udp_ports),
        )
    };
    let first = open();
    first
        .send(ViewerCommand::PairByCode {
            code: "123456".into(),
            device_name: "Window".into(),
        })
        .unwrap();
    event(&first, |e| {
        matches!(e, ViewerEvent::Pairing(PairingState::Paired(_)))
    });
    let handles = [first, open()];
    for h in &handles {
        h.send(ViewerCommand::Connect).unwrap();
    }
    for h in &handles {
        event(h, |e| matches!(e, ViewerEvent::Catalog(_)));
    }
    for (i, h) in handles.iter().enumerate() {
        h.send(ViewerCommand::StartStream {
            source: SourceSelector::Index(i as u32),
            width: 256,
            height: 128,
            fps: 30,
        })
        .unwrap();
    }
    event(&handles[0], |e| {
        matches!(e, ViewerEvent::StreamStarted { session: 1, .. })
    });
    first_started.send(()).unwrap();
    let mut streams = [None, None];
    for _ in 0..2 {
        let (i, media) = rx.recv_timeout(Duration::from_secs(3)).unwrap();
        streams[i] = Some(media);
    }
    let streams = streams.map(Option::unwrap);
    assert_ne!(streams[0].viewer.port(), streams[1].viewer.port());
    for frame in 1..=3 {
        for (i, media) in streams.iter().enumerate() {
            media.fragment(i as u16 * 10 + frame, 0, 1, IDR);
        }
        for (i, h) in handles.iter().enumerate() {
            let e = event(h, |e| matches!(e, ViewerEvent::Frame(_)));
            assert!(
                matches!(e, ViewerEvent::Frame(f) if f.pts_us == (i as i64*10+i64::from(frame))*1000)
            );
        }
    }
    for i in [0, 0, 1] {
        handles[i].send(ViewerCommand::StopStream).unwrap();
        event(
            &handles[i],
            |e| matches!(e, ViewerEvent::Terminated { reason } if reason == "stopped"),
        );
        if i == 0 {
            assert!(sessions.lock().unwrap()[1].is_some());
        }
    }
    assert_eq!(*sessions.lock().unwrap(), [None; 2]);
    drop(handles);
    host.join().unwrap();
}

#[test]
fn connect_recovers_both_orphans_before_start_without_claiming_a_live_socket() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let live = UdpSocket::bind("127.0.0.1:0").unwrap();
    let orphans = [(); 2].map(|()| UdpSocket::bind("127.0.0.1:0").unwrap());
    let rows = [
        json!({"session":1,"viewerAddr":live.local_addr().unwrap()}),
        json!({"session":2,"viewerAddr":orphans[0].local_addr().unwrap()}),
        json!({"session":3,"viewerAddr":orphans[1].local_addr().unwrap()}),
    ];
    drop(orphans);
    let dir = Temp::new();
    let ports = EnginePorts::open(&dir.0).unwrap();
    let keys = rows.each_ref().map(|row| {
        format!(
            "desktop.active.127.0.0.1:{port}:{}",
            row["viewerAddr"].as_str().unwrap()
        )
    });
    for (key, row) in keys.iter().zip(&rows) {
        ports.core.store.set(key, row.to_string()).unwrap();
    }
    let host = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut rows = rows.to_vec();
        let mut stopped = Vec::new();
        let mut retry_first = true;
        let mut media = None;
        for line in BufReader::new(stream.try_clone().unwrap()).lines() {
            let v: Value = serde_json::from_str(&line.unwrap()).unwrap();
            match v["command"].as_str().unwrap() {
                "getCatalog" => reply(&mut stream, json!({"displays":[{"index":0,"name":"Desk"}]})),
                "startStream" => {
                    stopped.sort_unstable();
                    assert_eq!(stopped, [2, 3]);
                    let link = HostMedia::prove(&v["args"]);
                    rows.push(json!({"session":4,"viewerAddr":link.viewer}));
                    media = Some(link);
                    reply(&mut stream, json!({"session":4}));
                }
                "getStatus" => reply(&mut stream, json!({"sessions":rows})),
                "stopStream" => {
                    let id = v["args"]["session"].as_u64().unwrap();
                    assert_ne!(id, 1);
                    if id == 2 && std::mem::take(&mut retry_first) {
                        writeln!(stream, "{}", json!({"ok":false,"error":"busy"})).unwrap();
                        continue;
                    }
                    rows.retain(|row| row["session"] != id);
                    stopped.push(id);
                    reply(&mut stream, json!({}));
                    if id == 4 {
                        assert!(media.is_some());
                        return;
                    }
                }
                other => panic!("unexpected {other}"),
            }
        }
        panic!("did not stop the orphaned stream");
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
    event(&h, |e| matches!(e, ViewerEvent::Catalog(_)));
    h.send(ViewerCommand::StartStream {
        source: SourceSelector::Index(0),
        width: 256,
        height: 128,
        fps: 30,
    })
    .unwrap();
    event(&h, |e| {
        matches!(e, ViewerEvent::StreamStarted { session: 4, .. })
    });
    h.send(ViewerCommand::Disconnect).unwrap();
    event(
        &h,
        |e| matches!(e,ViewerEvent::Terminated { reason } if reason=="stopped"),
    );
    host.join().unwrap();
    let ports = EnginePorts::open(&dir.0).unwrap();
    assert!(ports.core.store.get(&keys[0]).unwrap().is_some());
    for key in &keys[1..] {
        assert!(ports.core.store.get(key).unwrap().is_none());
    }
    drop(live);
}

#[test]
fn stalled_orphan_cleanup_reports_deadline_and_preserves_a_new_connection() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let dir = Temp::new();
    let ports = EnginePorts::open(&dir.0).unwrap();
    let orphan = UdpSocket::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    let row = json!({"session":2,"viewerAddr":orphan});
    let key = format!("desktop.active.127.0.0.1:{port}:{orphan}");
    ports.core.store.set(&key, row.to_string()).unwrap();
    let host = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
        let command =
            |line: String| serde_json::from_str::<Value>(&line).unwrap()["command"].clone();
        assert_eq!(command(lines.next().unwrap().unwrap()), "getStatus");
        reply(&mut stream, json!({"sessions":[row]}));
        assert_eq!(command(lines.next().unwrap().unwrap()), "getStatus");
        reply(&mut stream, json!({"sessions":[row]}));
        assert_eq!(command(lines.next().unwrap().unwrap()), "stopStream");
        assert!(lines.next().is_none());
        let (mut fresh, _) = listener.accept().unwrap();
        assert_eq!(
            command(BufReader::new(&fresh).lines().next().unwrap().unwrap()),
            "getCatalog"
        );
        reply(&mut fresh, json!({"displays":[]}));
        let (mut retried, _) = listener.accept().unwrap();
        let mut lines = BufReader::new(retried.try_clone().unwrap()).lines();
        for expected in ["getStatus", "getStatus", "stopStream", "getCatalog"] {
            assert_eq!(command(lines.next().unwrap().unwrap()), expected);
            reply(
                &mut retried,
                match expected {
                    "getStatus" => json!({"sessions":[row]}),
                    "getCatalog" => json!({"displays":[]}),
                    _ => json!({}),
                },
            );
        }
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
    let e = h.events.recv_timeout(Duration::from_secs(3)).unwrap();
    assert!(
        matches!(e, ViewerEvent::RecoveryPending {ref host, detail: Some(ref detail)} if host.port == port && detail.contains("session recovery deadline exceeded")),
        "{e:?}"
    );
    event(&h, |e| matches!(e, ViewerEvent::Catalog(_)));
    let store = EnginePorts::open(&dir.0).unwrap().core.store;
    assert!(store.get(&key).unwrap().is_some());
    h.send(ViewerCommand::Connect).unwrap();
    let cleared = h.events.recv_timeout(Duration::from_secs(3)).unwrap();
    assert!(
        matches!(cleared, ViewerEvent::RecoveryPending {host, detail: None} if host.port == port)
    );
    event(&h, |e| matches!(e, ViewerEvent::Catalog(_)));
    assert!(store.get(&key).unwrap().is_none());
    host.join().unwrap();
}

#[test]
fn concurrent_store_updates_are_visible_to_later_windows() {
    let dir = Temp::new();
    let start = Barrier::new(8);
    thread::scope(|s| {
        for i in 0..8 {
            let (start, dir) = (&start, &dir.0);
            s.spawn(move || {
                start.wait();
                let p = EnginePorts::open(dir).unwrap();
                for j in 0..8 {
                    p.core
                        .store
                        .set(&format!("window-{i}-{j}"), "ok".into())
                        .unwrap();
                }
            });
        }
    });
    let p = EnginePorts::open(&dir.0).unwrap();
    for i in 0..8 {
        for j in 0..8 {
            assert_eq!(
                p.core
                    .store
                    .get(&format!("window-{i}-{j}"))
                    .unwrap()
                    .as_deref(),
                Some("ok")
            );
        }
    }
}
