use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use secure_channel::{media_keys, DatagramSealer};
use serde_json::{json, Value};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    net::{SocketAddr, TcpListener, TcpStream, UdpSocket},
    path::PathBuf,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
use viewer_desktop::*;
#[path = "support/decoder.rs"]
mod decoder;
use decoder::CountingDecoder;

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        Self(std::env::temp_dir().join(format!("leftcar-viewer-test-{:x}", rand::random::<u64>())))
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
#[test]
fn credentials_and_pins_survive_reopening_private_file() {
    let d = Temp::new();
    let p = EnginePorts::open(&d.0).unwrap();
    let key = "A".repeat(43);
    p.core.store.set("token", "example".into()).unwrap();
    p.core
        .recent
        .persist_host_key("leftcar.local", 23456, &key)
        .unwrap();
    p.core
        .recent
        .persist_alias("leftcar.local", 23456, "alias.local")
        .unwrap();
    drop(p);
    let p = EnginePorts::open(&d.0).unwrap();
    assert_eq!(
        p.core.store.get("token").unwrap().as_deref(),
        Some("example")
    );
    assert_eq!(p.core.pins.get("leftcar.local", 23456), Some(key));
    assert_eq!(p.core.recent.entries().unwrap()[0].aliases, ["alias.local"]);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(d.0.join("credentials.json"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
    }
}

struct HostMedia {
    socket: UdpSocket,
    viewer: SocketAddr,
    send: DatagramSealer,
    key: [u8; 32],
    recv: DatagramSealer,
}
impl HostMedia {
    fn prove(args: &Value) -> Self {
        let key: [u8; 32] = URL_SAFE_NO_PAD
            .decode(args["mediaKey"].as_str().unwrap())
            .unwrap()
            .try_into()
            .unwrap();
        let keys = media_keys(&key);
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        socket
            .set_read_timeout(Some(Duration::from_millis(100)))
            .unwrap();
        let viewer =
            SocketAddr::from(([127, 0, 0, 1], args["viewerPort"].as_u64().unwrap() as u16));
        let host = Self {
            socket,
            viewer,
            send: DatagramSealer::new(keys.s2c),
            key,
            recv: DatagramSealer::new(keys.c2s),
        };
        let nonce = [b"LCH1".as_slice(), &rand::random::<[u8; 16]>()].concat();
        host.send(&nonce);
        assert_eq!(host.until(|_| true), nonce);
        host
    }
    fn send(&self, p: &[u8]) {
        self.socket
            .send_to(&self.send.seal(p).unwrap(), self.viewer)
            .unwrap();
    }
    fn until(&self, pred: impl Fn(&[u8]) -> bool) -> Vec<u8> {
        let until = Instant::now() + Duration::from_secs(3);
        let mut buf = [0; 2048];
        while Instant::now() < until {
            if let Ok((n, peer)) = self.socket.recv_from(&mut buf) {
                assert_eq!(peer, self.viewer);
                let p = self.recv.open(&buf[..n]).unwrap();
                if pred(&p) {
                    return p;
                }
            }
        }
        panic!("timed out waiting for UDP message");
    }
    fn ack_reliable(&self, packet: &[u8], last: &mut u32) -> bool {
        assert!(packet.starts_with(b"LCI1") && packet[9] & 1 == 1);
        let sequence = u32::from_be_bytes(packet[4..8].try_into().unwrap());
        if sequence != *last
            && sequence != last.wrapping_add(1)
            && !(packet[8] == 5 && (sequence.wrapping_sub(*last) as i32) > 0)
        {
            return false;
        }
        *last = sequence;
        self.send(&[b"LCA1".as_slice(), &packet[4..8], &[1]].concat());
        true
    }
    fn fragment(&self, id: u16, i: u16, count: u16, p: &[u8]) {
        let packet = [
            b"G".as_slice(),
            &i.to_be_bytes(),
            &count.to_be_bytes(),
            &id.to_le_bytes(),
            b"LT",
            &u64::from(id).to_be_bytes(),
            p,
        ]
        .concat();
        self.send(&packet);
    }
}
#[derive(PartialEq, Copy, Clone)]
enum Network {
    Healthy,
    ControlGranted,
    ForeignRelease,
    ReconfigureRejected,
    ReconfigureIdle,
    FallbackQuality,
    StatusLost,
    Unauthorized,
    StartLost,
    StartLostStopLost,
    Restart,
    BadStart,
}
struct Fixture {
    _dir: Temp,
    h: DesktopViewerHandle,
    media: HostMedia,
    next_media: mpsc::Receiver<HostMedia>,
    stopped: mpsc::Receiver<()>,
    reconfigurations: mpsc::Receiver<Value>,
    server: thread::JoinHandle<()>,
}
fn reply(stream: &mut TcpStream, v: Value) {
    writeln!(stream, "{}", json!({"ok":true,"result":v})).unwrap();
}
fn nearby_udp_ports() -> (UdpSocket, [u16; 2]) {
    (0..32)
        .find_map(|_| {
            let first_socket = UdpSocket::bind("0.0.0.0:0").ok()?;
            let first = first_socket.local_addr().ok()?.port();
            let last = first.checked_add(2)?;
            UdpSocket::bind(SocketAddr::from(([0, 0, 0, 0], first + 1))).ok()?;
            UdpSocket::bind(SocketAddr::from(([0, 0, 0, 0], last))).ok()?;
            Some((first_socket, [first, last]))
        })
        .expect("find three adjacent UDP ports")
}
impl Fixture {
    fn start() -> Self {
        Self::launch(Network::Healthy, Box::new(CountingDecoder::default()))
    }
    fn launch(mode: Network, decoder: Box<dyn FrameDecoder>) -> Self {
        let (_lease, range) = nearby_udp_ports();
        Self::launch_with_ports(mode, decoder, ViewerUdpPorts::try_from(range).unwrap())
    }
    fn launch_with_ports(
        mode: Network,
        decoder: Box<dyn FrameDecoder>,
        udp_ports: ViewerUdpPorts,
    ) -> Self {
        let dir = Temp::new();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let (tx, rx) = mpsc::channel();
        let (stop_tx, stopped) = mpsc::channel();
        let (reconfig_tx, reconfigurations) = mpsc::channel();
        let server = thread::spawn(move || {
            let mut viewer_port = None;
            let mut replaced = false;
            let mut stops = 0;
            let mut released = false;
            'connections: loop {
                let (mut stream, _) = listener.accept().unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(8)))
                    .unwrap();
                let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
                while let Some(Ok(line)) = lines.next() {
                    let v: Value = serde_json::from_str(&line).unwrap();
                    match v["command"].as_str().unwrap() {
                        "getCatalog" => reply(
                            &mut stream,
                            json!({"displays":[{"sourceId":"local:0","index":0,"name":"Test display"}]}),
                        ),
                        "startStream" => {
                            assert_eq!(v["args"]["sourceId"], "local:0");
                            viewer_port = v["args"]["viewerPort"].as_u64();
                            let host = HostMedia::prove(&v["args"]);
                            if mode == Network::BadStart {
                                reply(&mut stream, json!({"session":42,"width":"invalid"}));
                            }
                            if matches!(
                                mode,
                                Network::StartLost | Network::StartLostStopLost | Network::BadStart
                            ) {
                                tx.send(host).unwrap();
                                replaced = true;
                                continue 'connections;
                            }
                            let mut result =
                                json!({"session":42,"width":256,"height":128,"fps":30});
                            if mode == Network::FallbackQuality {
                                result["qualityState"] = "fallback".into();
                            }
                            reply(&mut stream, result);
                            tx.send(host).unwrap();
                        }
                        "reconfigureStream" => {
                            reconfig_tx.send(v["args"].clone()).unwrap();
                            if mode == Network::ReconfigureRejected {
                                writeln!(
                                    stream,
                                    "{}",
                                    json!({"ok":false,"error":"unsupported shape"})
                                )
                                .unwrap();
                            } else {
                                reply(
                                    &mut stream,
                                    json!({"session":42,"width":1600,"height":900,"fps":50,"qualityState":"fallback"}),
                                );
                            }
                        }
                        "requestInputEnable" => {
                            assert_eq!(v["args"]["session"], 42);
                            reply(&mut stream, json!({"state":"requested"}));
                        }
                        "releaseInput" => {
                            assert_eq!(v["args"]["session"], 42);
                            assert!(!released, "duplicate releaseInput");
                            if mode == Network::ForeignRelease {
                                writeln!(
                                    stream,
                                    "{}",
                                    json!({"ok":false,"error":"no such session"})
                                )
                                .unwrap();
                            } else {
                                released = true;
                                reply(&mut stream, json!({"state":"released"}));
                            }
                        }
                        "getStatus" if viewer_port.is_none() => {
                            reply(&mut stream, json!({"sessions":[]}))
                        }
                        "getStatus" if mode == Network::StatusLost && !replaced => {
                            replaced = true;
                            continue 'connections;
                        }
                        "getStatus" if mode == Network::Unauthorized => {
                            assert_eq!(v["token"], "test-device");
                            writeln!(stream, "{}", json!({"ok":false,"error":"unauthorized"}))
                                .unwrap();
                            return;
                        }
                        "getStatus"
                            if matches!(
                                mode,
                                Network::StartLost | Network::StartLostStopLost | Network::BadStart
                            ) =>
                        {
                            let port = viewer_port.unwrap();
                            reply(
                                &mut stream,
                                json!({"sessions":[{"session":41,"viewerAddr":if mode == Network::BadStart { "broken" } else { "127.0.0.1:1" }},{"session":42,"viewerAddr":format!("127.0.0.1:{port}")}]}),
                            );
                        }
                        "getStatus" => reply(
                            &mut stream,
                            json!({"sessions":[{"session":42,"viewerAddr":format!("127.0.0.1:{}", viewer_port.unwrap()),"inputEnabled":matches!(mode, Network::ControlGranted | Network::ForeignRelease) && !released}]}),
                        ),
                        "stopStream" => {
                            assert_eq!(v["args"]["session"], 42);
                            stops += 1;
                            if mode == Network::BadStart && stops == 1
                                || mode == Network::StartLostStopLost && stops <= 3
                            {
                                writeln!(
                                    stream,
                                    "{}",
                                    json!({"ok":false,"error":"injected stop failure"})
                                )
                                .unwrap();
                                continue 'connections;
                            }
                            stop_tx.send(()).ok();
                            reply(&mut stream, json!({}));
                            if mode == Network::Restart && stops == 1 {
                                continue;
                            }
                            return;
                        }
                        other => panic!("unexpected command {other}"),
                    }
                }
                panic!("control disconnected without stopStream");
            }
        });
        let ports = EnginePorts::open(&dir.0).unwrap().with_udp_ports(udp_ports);
        ports
            .core
            .store
            .set(
                &viewer_app_core::pairing::token_key("127.0.0.1", addr.port()),
                "test-device".into(),
            )
            .unwrap();
        let h = DesktopViewer::start(
            EngineOptions {
                target: HostTarget {
                    host: "127.0.0.1".into(),
                    port: addr.port(),
                },
                decoder: Some(decoder),
            },
            ports,
        );
        h.send(ViewerCommand::Connect).unwrap();
        assert!(matches!(
            h.events.recv_timeout(Duration::from_secs(2)).unwrap(),
            ViewerEvent::Catalog(_)
        ));
        if mode == Network::ReconfigureIdle {
            h.send(reconfigure::request()).unwrap();
        }
        h.send(ViewerCommand::StartStream {
            source: SourceSelector::Id("local:0".into()),
            width: 256,
            height: 128,
            fps: 30,
        })
        .unwrap();
        if !matches!(
            mode,
            Network::StartLost | Network::StartLostStopLost | Network::BadStart
        ) {
            let event = h.events.recv_timeout(Duration::from_secs(2)).unwrap();
            assert!(
                matches!(event, ViewerEvent::StreamStarted { session: 42, .. }),
                "{event:?}"
            );
        }
        let media = rx.recv_timeout(Duration::from_secs(2)).unwrap();
        Self {
            _dir: dir,
            h,
            media,
            next_media: rx,
            stopped,
            reconfigurations,
            server,
        }
    }
    fn until(&self, p: impl Fn(&ViewerEvent) -> bool) -> ViewerEvent {
        let until = Instant::now() + Duration::from_secs(5);
        loop {
            let e = self
                .h
                .events
                .recv_timeout(until.saturating_duration_since(Instant::now()))
                .unwrap();
            assert!(!matches!(e, ViewerEvent::Error(_)), "{e:?}");
            if p(&e) {
                return e;
            }
        }
    }
    fn stop(self) {
        self.h.send(ViewerCommand::StopStream).unwrap();
        let release = self.media.until(|p| p.starts_with(b"LCI1") && p[8] == 5);
        assert_eq!(release.len(), 10);
        self.media.until(|p| p == b"BYE");
        self.until(|e| matches!(e,ViewerEvent::Terminated{reason} if reason=="stopped"));
        self.server.join().unwrap();
    }
}
#[path = "support/reconfigure.rs"]
mod reconfigure;
#[path = "support/regressions.rs"]
mod regressions;
#[path = "support/windows.rs"]
mod windows;
const IDR: &[u8] = &[0, 0, 0, 1, 0x65, 0x88, 0x84];

#[test]
fn stream_offers_the_next_free_port_inside_the_configured_range() {
    let (_occupied, [first, _]) = nearby_udp_ports();
    let range = [first, first + 1];
    let f = Fixture::launch_with_ports(
        Network::Healthy,
        Box::new(CountingDecoder::default()),
        ViewerUdpPorts::try_from(range).unwrap(),
    );
    assert_eq!(f.media.viewer.port(), range[1]);
    f.stop();
}

#[test]
#[ignore = "requires the system OpenH264 runtime; exercised in Linux CI"]
fn sealed_loopback_decodes_black_then_white_and_releases_input() {
    let decoder = viewer_decoder::OpenH264Decoder::open().expect("OpenH264 runtime");
    let f = Fixture::launch(Network::Healthy, Box::new(decoder));
    let sps = [
        103, 66, 192, 10, 218, 37, 176, 17, 0, 0, 3, 0, 1, 0, 0, 3, 0, 2, 143, 18, 38, 160,
    ];
    let pps = [104, 206, 15, 200];
    f.media.send(
        &[
            b"CFG".as_slice(),
            &(sps.len() as u32).to_be_bytes(),
            &sps,
            &(pps.len() as u32).to_be_bytes(),
            &pps,
        ]
        .concat(),
    );
    f.until(|e| matches!(e, ViewerEvent::DecoderConfig(_)));
    for (id, tail, luma) in [(1, [9, 2, 201], 16), (2, [8, 246, 73], 235)] {
        let idr = [
            0, 0, 1, 101, 136, 132, 58, 38, 40, 0, tail[0], tail[1], tail[2], 215, 94,
        ];
        f.media.fragment(id, 1, 2, &idr[8..]);
        f.media.fragment(id, 0, 2, &idr[..8]);
        let ViewerEvent::Frame(frame) = f.until(|e| matches!(e, ViewerEvent::Frame(_))) else {
            unreachable!()
        };
        assert_eq!(
            (frame.width, frame.height, frame.pts_us),
            (32, 32, i64::from(id) * 1000)
        );
        assert!(frame.y.len() >= frame.y_stride * 32);
        for row in frame.y.chunks_exact(frame.y_stride).take(32) {
            assert_eq!(&row[..32], &[luma; 32]);
        }
        f.h.send(ViewerCommand::FramePresented).unwrap();
    }
    f.stop();
}

#[test]
fn sealed_proof_parity_repair_and_decoder_events_in_order() {
    let f = Fixture::start();
    let m = &f.media;
    m.send(
        &[
            b"CFG".as_slice(),
            &1u32.to_be_bytes(),
            &[0x67],
            &1u32.to_be_bytes(),
            &[0x68],
        ]
        .concat(),
    );
    f.until(|e| matches!(e, ViewerEvent::DecoderConfig(_)));
    let parts = vec![IDR[..4].to_vec(), IDR[4..].to_vec()];
    let fec = fec_core::encode_group(&parts).unwrap();
    m.fragment(7, 0, 2, &parts[0]);
    let parity = [
        b"P".as_slice(),
        &7u16.to_le_bytes(),
        &[2, 0],
        &0u16.to_be_bytes(),
        &2u16.to_be_bytes(),
        b"LT",
        &7u64.to_be_bytes(),
        &fec.parity[0],
    ]
    .concat();
    m.send(&parity);
    let au = f.until(|e| matches!(e, ViewerEvent::AccessUnit(_)));
    assert!(
        matches!(au,ViewerEvent::AccessUnit(AccessUnit{data,keyframe:true,pts_us:7000,..}) if data==IDR)
    );
    f.until(|e| matches!(e, ViewerEvent::Frame(DecodedFrame { pts_us: 7000, .. })));
    f.stop();
}
#[test]
fn incomplete_au_nak_then_gap_triggers_feedback_and_idr() {
    let f = Fixture::start();
    let m = &f.media;
    m.fragment(1, 0, 1, IDR);
    f.until(|e| matches!(e, ViewerEvent::AccessUnit(_)));
    m.until(|p| p.starts_with(b"LCF1"));
    m.fragment(2, 0, 2, b"abc");
    m.fragment(3, 0, 1, &[0, 0, 1, 0x41, 42]);
    let nak = m.until(|p| p.starts_with(b"NAK"));
    assert_eq!(
        leftcar_viewer::media_datagram::parse_nack_request(&nak),
        Some((2, vec![1]))
    );
    let mut feedback = false;
    let mut idr = false;
    let until = Instant::now() + Duration::from_secs(2);
    while !(idr && feedback) {
        assert!(Instant::now() < until);
        let p = m.until(|p| p.starts_with(b"LCF1") || p == b"IDR");
        idr |= p == b"IDR";
        feedback |= p.starts_with(b"LCF1") && p[4..8] == 1u32.to_be_bytes();
    }
    f.stop();
}
#[test]
fn input_retries_identical_sequence_then_advances_on_sealed_ack() {
    let f = Fixture::start();
    let m = &f.media;
    m.send(b"LCS1\x01");
    f.until(|e| matches!(e, ViewerEvent::InputStatus { enabled: true }));
    let key = |down| {
        ViewerCommand::SendInput(InputEvent::Key {
            key_code: 29,
            meta_state: 0,
            down,
            repeat: 0,
        })
    };
    f.h.send(key(true)).unwrap();
    f.h.send(key(false)).unwrap();
    let key_packet = |p: &[u8]| p.starts_with(b"LCI1") && p[8] == 4;
    let first = m.until(key_packet);
    assert_eq!(m.until(key_packet), first);
    m.send(&[b"LCA1".as_slice(), &first[4..8], &[1]].concat());
    let next = m.until(key_packet);
    assert_ne!(first[4..8], next[4..8]);
    assert_eq!(next[18], 0);
    f.stop();
}
#[test]
fn control_request_is_not_permission_to_send_input() {
    let f = Fixture::start();
    f.h.send(ViewerCommand::RequestControl).unwrap();
    f.until(|e| matches!(e, ViewerEvent::InputStatus { enabled: false }));
    f.h.send(ViewerCommand::SendInput(InputEvent::Text("locked".into())))
        .unwrap();
    let release = f.media.until(|p| p.starts_with(b"LCI1"));
    assert_eq!(release[8], 5);
    f.media
        .send(&[b"LCA1".as_slice(), &release[4..8], &[0]].concat());
    f.media.until(|p| {
        assert!(!p.starts_with(b"LCI1") || p[8] != 6);
        p.starts_with(b"LCP1")
    });
    f.stop();
}
#[test]
fn missing_three_probes_without_media_stops_host_session() {
    let f = Fixture::start();
    let e = f.until(|e| matches!(e, ViewerEvent::Terminated { .. }));
    assert!(
        matches!(e,ViewerEvent::Terminated{reason} if reason.contains("three unanswered probes"))
    );
    f.server.join().unwrap();
}
