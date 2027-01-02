//! Linux Host backend: wlr-screencopy capture + H.264/HEVC via hardware
//! NVENC or H.264 via hardware VAAPI (software openh264 fallback) + wlr
//! virtual pointer/keyboard injection,
//! wired into the shared control and media planes. The session shape mirrors
//! `windows_backend` (two OS threads per session: input receiver,
//! capture→encode→send worker).

mod convert;
mod encoder;
mod input;
mod nvenc;
mod vaapi;
mod wayland;

use std::collections::HashMap;
use std::net::{SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::backend::CaptureBackend;
use crate::input_gate::InputGate;
use crate::media_adaptive::{
    adaptive_config, initial_bitrate, AdaptiveController, AdaptiveDecision, WindowObservation,
    ADAPTIVE_WINDOW,
};
use crate::media_feedback::{latency_probe_response, ReceiverFeedback};
use crate::media_pacing::{DrainIo, MediaPacer};
use crate::media_retransmit::RetransmitRing;
use crate::media_sender::{MediaSender, MediaSocket, TerminationReason};
use crate::wire::{self, InputDecision, InputSequencer, VideoCodec};
use control_contract::host::{CaptureBackendInfo, DisplayInfo, EncoderExperiment, StatsInfo};
use control_contract::udp_stability::AppliedUdpStability;
use input::InputInjector;
use secure_channel::DatagramSealer;
use wayland::{GlobalAvailability, OutputInfo, ScreenCopier};

const CAPTURE_BACKEND_ID: &str = "wlrootsScreencopy";

/// The viewer emits authenticated traffic at 1 Hz (latency probes and
/// receiver feedback). Silence beyond this budget while a session is running
/// means the peer is gone: the UDP socket may never error, so the
/// input receiver reaps the session itself. Same budget as Windows.
const VIEWER_CONTACT_TIMEOUT: Duration = Duration::from_secs(15);

pub struct LinuxBackend {
    availability: GlobalAvailability,
    next_handle: AtomicU32,
    sessions: Mutex<HashMap<u32, Arc<LinuxSession>>>,
}

pub(crate) struct LinuxSession {
    access: crate::source_grants::CaptureAccess,
    stop: AtomicBool,
    input_gate: InputGate,
    force_keyframe: AtomicBool,
    /// Milliseconds since input worker start of the last authenticated viewer
    /// datagram (feedback, probe, input, or BYE). Zero until first contact.
    last_viewer_contact_ms: AtomicU64,
    last_receiver_feedback: Mutex<Option<Instant>>,
    pub(crate) stats: Mutex<StatsInfo>,
    /// Receiver evidence since the last adaptive window; the input worker
    /// reports, the capture worker decides (bitrate, FEC parity).
    adaptive_window: Mutex<AdaptiveWindow>,
    /// Echoed fragments for the viewer's `NAK` requests.
    retransmit: Mutex<RetransmitRing>,
    /// Parity rows per full FEC group the capture worker currently sends.
    fec_parity: AtomicU32,
    injector: Option<Mutex<InputInjector>>,
    threads: Mutex<Vec<JoinHandle<()>>>,
    /// Shares this exact session's endpoint, writer lock and nonce sequence.
    notice_sender: MediaSender,
    /// c2s opener for every viewer datagram (input, feedback, probes, BYE).
    crypto_rx: DatagramSealer,
}

impl LinuxBackend {
    pub fn new() -> Result<Self, String> {
        // Fail before the UI opens when the compositor cannot serve capture at
        // all — the dashboard would otherwise show a catalog that can never
        // start (same fail-early rule as the WGC probe on Windows).
        let availability = wayland::probe_globals()?;
        if !availability.supports_capture() {
            return Err(
                "this Wayland compositor does not advertise wl_output + zwlr_screencopy_manager_v1 (a wlroots-based compositor like Hyprland is required)"
                    .into(),
            );
        }
        if !availability.supports_input() {
            eprintln!(
                "leftcar: virtual input protocols are unavailable; remote input stays disabled"
            );
        }
        Ok(Self {
            availability,
            next_handle: AtomicU32::new(1),
            sessions: Mutex::new(HashMap::new()),
        })
    }

    fn retire(&self, handle: u32, reason: Option<TerminationReason>) -> Result<(), String> {
        let session = self
            .sessions
            .lock()
            .unwrap()
            .remove(&handle)
            .ok_or_else(|| format!("no such Linux capture handle {handle}"))?;
        session.stop.store(true, Ordering::Release);
        session.input_gate.retire();
        let _ = session.notice_sender.notify_retirement(reason);
        let released_input = release_all(&session.injector);
        let threads = std::mem::take(&mut *session.threads.lock().unwrap());
        for thread in threads {
            let _ = thread.join();
        }
        session.stats.lock().unwrap().state = "stopped".into();
        released_input
    }
}

impl CaptureBackend for LinuxBackend {
    fn platform(&self) -> &'static str {
        "linux"
    }

    fn stop_with_reason(&self, handle: u32, reason_code: u8) -> Result<(), String> {
        self.retire(handle, Some(TerminationReason::try_from(reason_code)?))
    }

    fn capture_backends(&self) -> Vec<CaptureBackendInfo> {
        vec![CaptureBackendInfo {
            id: CAPTURE_BACKEND_ID.into(),
            label: "wlroots Screencopy".into(),
            hint: "권장 · Wayland 화면 복사 + NVENC/VAAPI 하드웨어 인코딩(소프트웨어 폴백)".into(),
        }]
    }

    fn list_displays(&self) -> Result<Vec<DisplayInfo>, String> {
        let outputs = wayland::list_outputs()?;
        if outputs.is_empty() {
            return Err("Wayland reported no active outputs".into());
        }
        Ok(outputs
            .into_iter()
            .enumerate()
            .map(|(index, output)| DisplayInfo {
                // Without a stable wl_output v4 name there is no grant key —
                // the output stays listed but ungrantable (Windows mirrors
                // follow the same rule).
                source_id: output
                    .stable_name
                    .then(|| format!("linux:output:{}", output.name)),
                index: index as u32,
                name: output.name,
                width: output.width.max(0) as u32,
                height: output.height.max(0) as u32,
            })
            .collect())
    }

    fn start(
        &self,
        _source_index: u32,
        ip: &str,
        port: u16,
        width: u32,
        height: u32,
        fps: u32,
        capture_backend: &str,
        media_transport: &str,
        _content_mode: &str,
        _encoder_experiment: EncoderExperiment,
        _udp_stability: &AppliedUdpStability,
        media_key: &[u8; 32],
        access: Option<&crate::source_grants::CaptureAccess>,
    ) -> Result<u32, String> {
        if media_transport != "udp" {
            return Err(
                "Linux backend supports Wi-Fi UDP media in v1 (USB/AOAP follows later)".into(),
            );
        }
        if capture_backend != CAPTURE_BACKEND_ID {
            return Err(format!(
                "unsupported Linux capture backend: {capture_backend}"
            ));
        }
        let access = access.ok_or("Host source authorization is required")?;
        let _admission = access.lease.enter().ok_or("source authorization revoked")?;
        let target = select_output(&access.source_id)?;

        // Random LCH1 nonce: freshness for the reachability proof. The media
        // key — possession of it — is the actual authentication. The receive
        // side opens viewer frames under the derived c2s key.
        let mut nonce = [0u8; 32];
        secure_channel::random_bytes(&mut nonce);
        let challenge = wire::challenge(&nonce);
        let crypto_rx = DatagramSealer::new(secure_channel::media_keys(media_key).c2s);
        let socket = UdpSocket::bind(("0.0.0.0", 0))
            .map_err(|error| format!("bind media socket: {error}"))?;
        let peer = SocketAddr::new(
            ip.parse()
                .map_err(|error| format!("invalid viewer IP {ip}: {error}"))?,
            port,
        );
        socket
            .set_write_timeout(Some(Duration::from_millis(20)))
            .map_err(|error| format!("configure media socket: {error}"))?;
        let socket = Arc::new(socket);
        let sender = MediaSender::new(MediaSocket::UdpTo(socket.clone(), peer), media_key)
            .with_access(access);
        let media_peer =
            prove_udp_reachability(&socket, &sender, &crypto_rx, &challenge, ip, port)?;
        let sender = sender.redirected_to(media_peer);
        let input_socket = socket
            .try_clone()
            .map_err(|error| format!("clone Linux input socket: {error}"))?;

        let handle = self.next_handle.fetch_add(1, Ordering::Relaxed).max(1);
        let mut initial_stats = initial_stats(width, height, fps, VideoCodec::H264);
        initial_stats.media_transport = media_transport.into();
        initial_stats.capture_backend = CAPTURE_BACKEND_ID.into();
        let session = Arc::new(LinuxSession {
            access: access.clone(),
            stop: AtomicBool::new(false),
            input_gate: InputGate::new(sender.clone()),
            force_keyframe: AtomicBool::new(true),
            last_viewer_contact_ms: AtomicU64::new(0),
            last_receiver_feedback: Mutex::new(None),
            stats: Mutex::new(initial_stats),
            adaptive_window: Mutex::new(AdaptiveWindow::default()),
            retransmit: Mutex::new(RetransmitRing::new()),
            fec_parity: AtomicU32::new(crate::fec::DEFAULT_FULL_GROUP_PARITY as u32),
            injector: build_injector(self.availability, &target)?,
            threads: Mutex::new(Vec::new()),
            notice_sender: sender.clone(),
            crypto_rx,
        });

        let _ = session.input_gate.publish();
        let input_session = session.clone();
        let input_sender = sender.clone();
        let input_thread = std::thread::Builder::new()
            .name(format!("leftcar-linux-input-{handle}"))
            .spawn(move || run_udp_input(input_socket, input_sender, input_session))
            .map_err(|error| format!("spawn Linux input receiver: {error}"))?;

        let capture_session = session.clone();
        let target_name = target.name.clone();
        let capture_thread = match std::thread::Builder::new()
            .name(format!("leftcar-linux-capture-{handle}"))
            .spawn(move || {
                if let Err(error) = run_capture(
                    sender,
                    capture_session.clone(),
                    &target_name,
                    width,
                    height,
                    fps,
                ) {
                    let mut stats = capture_session.stats.lock().unwrap();
                    stats.state = "error".into();
                    stats.error = Some(error);
                    capture_session.stop.store(true, Ordering::Release);
                }
            }) {
            Ok(thread) => thread,
            Err(error) => {
                // Never leave the already-running input thread orphaned: stop
                // the session so its loop exits, then join it.
                session.stop.store(true, Ordering::Release);
                session.input_gate.retire();
                // Best-effort cleanup on an already-failing path.
                let _ = release_all(&session.injector);
                let _ = input_thread.join();
                return Err(format!("spawn Linux capture worker: {error}"));
            }
        };
        session
            .threads
            .lock()
            .unwrap()
            .extend([input_thread, capture_thread]);
        self.sessions.lock().unwrap().insert(handle, session);
        Ok(handle)
    }

    fn stop(&self, handle: u32) -> Result<(), String> {
        // Reconfigure/ordinary retirement leaves the existing Viewer window.
        self.retire(handle, None)
    }

    fn stats(&self, handle: u32) -> Result<StatsInfo, String> {
        self.sessions
            .lock()
            .unwrap()
            .get(&handle)
            .map(|session| {
                let mut stats = session.stats.lock().unwrap().clone();
                stats.receiver_feedback_age_ms = session
                    .last_receiver_feedback
                    .lock()
                    .unwrap()
                    .map(|last| last.elapsed().as_millis().min(u128::from(u64::MAX)) as u64);
                stats
            })
            .ok_or_else(|| format!("no such Linux capture handle {handle}"))
    }

    fn input_permission(&self) -> Result<bool, String> {
        // wlr virtual input protocols have no permission prompt; availability
        // at startup is the whole story. Missing protocols keep input off.
        Ok(self.availability.supports_input())
    }

    fn request_input_permission(&self) -> Result<bool, String> {
        self.input_permission()
    }

    fn set_input_enabled(&self, handle: u32, enabled: bool) -> Result<(), String> {
        let session = self
            .sessions
            .lock()
            .unwrap()
            .get(&handle)
            .cloned()
            .ok_or_else(|| format!("no such Linux capture handle {handle}"))?;
        let _operation = if enabled {
            Some(
                session
                    .access
                    .lease
                    .enter()
                    .ok_or("source authorization revoked")?,
            )
        } else {
            None
        };
        let Some(injector) = &session.injector else {
            // Fail closed: the control plane leaves the session locked, same
            // as the macOS path without OS input permission.
            return Err("remote input is unavailable on this host".into());
        };
        session.input_gate.set_enabled(enabled);
        if !enabled {
            injector.lock().unwrap().release_all()?;
        }
        Ok(())
    }
}

/// Virtual input devices live on the input thread; the injector is created up
/// front so `set_input_enabled` can always release held keys even before the
/// thread used them. Without the compositor's virtual input protocols the
/// session starts capture-only and input stays locked (F-6: degrade, not fail).
fn build_injector(
    availability: GlobalAvailability,
    target: &OutputInfo,
) -> Result<Option<Mutex<InputInjector>>, String> {
    if !availability.supports_input() {
        return Ok(None);
    }
    let devices = wayland::VirtualInput::new()?;
    let outputs = wayland::list_outputs()?;
    let min_x = outputs.iter().map(|o| o.x).min().unwrap_or(0);
    let min_y = outputs.iter().map(|o| o.y).min().unwrap_or(0);
    let max_x = outputs.iter().map(|o| o.x + o.width).max().unwrap_or(0);
    let max_y = outputs.iter().map(|o| o.y + o.height).max().unwrap_or(0);
    let injector = InputInjector::new(
        devices,
        target.x - min_x,
        target.y - min_y,
        target.width.max(1) as u32,
        target.height.max(1) as u32,
        (max_x - min_x).max(1) as u32,
        (max_y - min_y).max(1) as u32,
    )?;
    Ok(Some(Mutex::new(injector)))
}

/// Release every held key/button when an injector exists; a capture-only
/// session (no virtual input) has nothing held.
fn release_all(injector: &Option<Mutex<InputInjector>>) -> Result<(), String> {
    match injector {
        Some(injector) => injector.lock().unwrap().release_all(),
        None => Ok(()),
    }
}

fn select_output(source_id: &str) -> Result<OutputInfo, String> {
    let expected = source_id
        .strip_prefix("linux:output:")
        .ok_or("source display is unavailable")?;
    let outputs = wayland::list_outputs()?;
    let mut matches = outputs.into_iter().filter(|output| output.name == expected);
    let output = matches.next().ok_or("source display is unavailable")?;
    if expected.is_empty() || matches.next().is_some() {
        return Err("source display identity is ambiguous".into());
    }
    Ok(output)
}

/// Identify which output a granted source_id points at, for the capture
/// worker's re-resolution at session start.
fn source_target_name(source_id: &str) -> Result<String, String> {
    select_output(source_id).map(|output| output.name)
}

/// Same proof as the Windows backend: sealed LCH1 challenge, 60 attempts,
/// 50 ms apart, echo required under the derived c2s key. The echo may come
/// from another port than the declared one — NAT (and the emulator's
/// user-mode network) rewrites the viewer's source port — but only from the
/// control peer's IP. Returns the echo's source: that address is the one the
/// viewer's own datagram proved reachable, so it becomes the media destination.
fn prove_udp_reachability(
    socket: &UdpSocket,
    sender: &MediaSender,
    crypto_rx: &DatagramSealer,
    challenge: &[u8],
    ip: &str,
    port: u16,
) -> Result<SocketAddr, String> {
    socket
        .set_read_timeout(Some(Duration::from_millis(50)))
        .map_err(|error| format!("configure reachability timeout: {error}"))?;
    let peer_ip = sender
        .udp_peer()
        .map(|peer| peer.ip())
        .ok_or("media destination must be a UDP peer")?;
    let mut response = [0u8; 65_535];
    for attempt in 0..60 {
        if attempt % 4 == 0 {
            let _ = sender.send(challenge);
        }
        match socket.recv_from(&mut response) {
            Ok((size, source)) => {
                if size > 256 || source.ip() != peer_ip {
                    continue;
                }
                let opened = crypto_rx.open(&response[..size]).ok();
                if opened.as_deref() == Some(challenge) {
                    socket
                        .set_read_timeout(Some(Duration::from_millis(50)))
                        .map_err(|error| format!("configure input timeout: {error}"))?;
                    return Ok(source);
                }
            }
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) => {}
            Err(error) => return Err(format!("UDP reachability proof receive failed: {error}")),
        }
    }
    Err(format!("UDP reachability proof failed for {ip}:{port}"))
}

#[cfg(all(test, target_os = "linux"))]
mod reachability_tests {
    use super::*;

    fn fixtures() -> (
        UdpSocket,
        UdpSocket,
        [u8; 32],
        DatagramSealer,
        DatagramSealer,
        DatagramSealer,
        Vec<u8>,
    ) {
        let host = UdpSocket::bind("127.0.0.1:0").unwrap();
        let declared = UdpSocket::bind("127.0.0.1:0").unwrap();
        let media_key = [7u8; 32];
        let keys = secure_channel::media_keys(&media_key);
        let mut nonce = [0u8; 32];
        secure_channel::random_bytes(&mut nonce);
        (
            host,
            declared,
            media_key,
            DatagramSealer::new(keys.c2s),
            DatagramSealer::new(keys.c2s),
            DatagramSealer::new(keys.s2c),
            wire::challenge(&nonce),
        )
    }

    fn sender_to(host: &UdpSocket, declared: SocketAddr, media_key: &[u8; 32]) -> MediaSender {
        MediaSender::new(
            MediaSocket::UdpTo(Arc::new(host.try_clone().unwrap()), declared),
            media_key,
        )
    }

    #[test]
    fn echo_from_a_remapped_source_port_is_accepted_and_becomes_the_media_destination() {
        // The "viewer" answers from another socket, the way a NAT (or the
        // Android emulator) rewrites the source port of its reply.
        let (host, declared, media_key, crypto_rx, viewer_tx, viewer_rx, challenge) = fixtures();
        let declared_addr = declared.local_addr().unwrap();
        let (reply_port, reply_source) = std::sync::mpsc::channel();
        let viewer = std::thread::spawn(move || {
            let mut packet = [0u8; 1024];
            let (size, host) = declared.recv_from(&mut packet).unwrap();
            let plain = viewer_rx.open(&packet[..size]).expect("challenge opens");
            // A second sealed datagram from a *different* port than declared.
            let mapped = UdpSocket::bind("127.0.0.1:0").unwrap();
            let _ = reply_port.send(mapped.local_addr().unwrap().port());
            let _ = mapped.send_to(&viewer_tx.seal(&plain).unwrap(), host);
        });
        let sender = sender_to(&host, declared_addr, &media_key);
        let source = prove_udp_reachability(
            &host,
            &sender,
            &crypto_rx,
            &challenge,
            "127.0.0.1",
            declared_addr.port(),
        )
        .expect("an echo from the same IP is accepted");
        viewer.join().unwrap();
        assert_eq!(source.port(), reply_source.recv().unwrap());
        assert_ne!(source.port(), declared_addr.port());
        let redirected = sender.redirected_to(source);
        assert_eq!(redirected.udp_peer(), Some(source));
        assert_eq!(
            sender.udp_peer(),
            Some(declared_addr),
            "the original is unchanged"
        );
    }

    #[test]
    fn an_echo_from_another_ip_is_still_refused() {
        let (host, declared, media_key, crypto_rx, viewer_tx, viewer_rx, challenge) = fixtures();
        let declared_addr = declared.local_addr().unwrap();
        let impostor = std::thread::spawn(move || {
            // Learns the host address from the challenge on the declared
            // port, then answers from another loopback address.
            let mut packet = [0u8; 1024];
            let (size, host) = declared.recv_from(&mut packet).unwrap();
            let plain = viewer_rx.open(&packet[..size]).expect("challenge opens");
            let other = UdpSocket::bind("127.0.0.2:0").unwrap();
            let _ = other.send_to(&viewer_tx.seal(&plain).unwrap(), host);
        });
        let sender = sender_to(&host, declared_addr, &media_key);
        let outcome = prove_udp_reachability(
            &host,
            &sender,
            &crypto_rx,
            &challenge,
            "127.0.0.1",
            declared_addr.port(),
        );
        impostor.join().unwrap();
        assert!(
            outcome.is_err(),
            "an echo from another IP must not pass: {outcome:?}"
        );
    }
}

fn run_udp_input(socket: UdpSocket, sender: MediaSender, session: Arc<LinuxSession>) {
    let mut sequencer = InputSequencer::default();
    sequencer.reset();
    // Consume complete datagrams so oversized unauthenticated UDP cannot grow
    // allocations. authenticate_udp_control rejects anything above the 640B
    // control envelope limit before AEAD allocation/work.
    let mut packet = [0u8; 65_535];
    let started = Instant::now();
    while !session.stop.load(Ordering::Acquire) {
        // An invalid datagram flood must not postpone the liveness deadline.
        check_viewer_health(&session, started);
        if session.stop.load(Ordering::Acquire) {
            break;
        }
        let (size, source) = match socket.recv_from(&mut packet) {
            Ok(received) => received,
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                check_viewer_health(&session, started);
                continue;
            }
            Err(error) => {
                set_session_error(&session, format!("Linux input receive failed: {error}"));
                break;
            }
        };
        let received_ms = wall_clock_ms();
        let Some((message, reply_sender)) =
            sender.authenticate_udp_control(&session.crypto_rx, &packet[..size], source)
        else {
            continue;
        };
        process_authenticated_message(
            &message,
            &session,
            &mut sequencer,
            &sender,
            &reply_sender,
            started,
            received_ms,
        );
    }
    session.stop.store(true, Ordering::Release);
    session.input_gate.retire();
    let _ = release_all(&session.injector);
}

/// Receiver counters of one adaptive window. The viewer reports cumulative
/// values; the capture worker turns them into per-window deltas.
#[derive(Default)]
struct AdaptiveWindow {
    frame_gaps: u32,
    incomplete_aus: u32,
    stale_frames: u32,
    rtt_ms: Option<u32>,
    /// `NAK` bodies received since the last window; host-side, so a plain
    /// count rather than a cumulative maximum.
    retransmit_requests: u32,
    /// Retransmitted datagrams the socket refused (host-side count).
    retransmit_send_failures: u32,
}

/// Previously seen cumulative counters, for the delta of the next window.
#[derive(Default)]
struct AdaptiveBaseline {
    frame_gaps: u32,
    incomplete_aus: u32,
    stale_frames: u32,
}

/// Answer a selective-retransmit request from the ring. Retransmits leave
/// through the media destination (the viewer binds one media port and only
/// accepts that peer address there) and bypass the pacer: they are already
/// late and the viewer holds its reorder window for them.
fn retransmit_requested(
    sender: &MediaSender,
    session: &Arc<LinuxSession>,
    au_id: u16,
    indexes: &[u16],
) {
    let served = session
        .retransmit
        .lock()
        .unwrap()
        .serve(au_id, indexes, Instant::now());
    {
        let mut window = session.adaptive_window.lock().unwrap();
        window.retransmit_requests = window.retransmit_requests.saturating_add(1);
    }
    {
        let mut stats = session.stats.lock().unwrap();
        stats.udp_send_retries += served.packets.len() as i64;
        stats.recovery_requests_suppressed += served.missed as i64;
    }
    for packet in &served.packets {
        if let Err(error) = sender.send(packet) {
            eprintln!("leftcar: linux retransmit failed: {error}");
            session
                .adaptive_window
                .lock()
                .unwrap()
                .retransmit_send_failures += 1;
            break;
        }
    }
}

fn process_authenticated_message(
    message: &[u8],
    session: &Arc<LinuxSession>,
    sequencer: &mut InputSequencer,
    media_sender: &MediaSender,
    sender: &MediaSender,
    started: Instant,
    received_ms: u64,
) {
    let Some(_permission) = session.access.lease.enter() else {
        session.stop.store(true, Ordering::Release);
        return;
    };
    session
        .last_viewer_contact_ms
        .store(started.elapsed().as_millis() as u64, Ordering::Release);
    if message == b"BYE" {
        session.stop.store(true, Ordering::Release);
        return;
    }
    if message == b"IDR" {
        session.force_keyframe.store(true, Ordering::Release);
        session.stats.lock().unwrap().recovery_keyframes += 1;
    }
    if let Some((au_id, indexes)) = wire::parse_nack_request(message) {
        retransmit_requested(media_sender, session, au_id, &indexes);
        return;
    }
    if session.input_gate.refresh_on_control(message) {
        return;
    }
    if let Some(response) = latency_probe_response(message, received_ms, wall_clock_ms()) {
        let _ = sender.send(&response);
        return;
    }
    if let Some(feedback) = ReceiverFeedback::parse(message) {
        {
            let mut stats = session.stats.lock().unwrap();
            stats.receiver_frame_gaps = stats
                .receiver_frame_gaps
                .max(i64::from(feedback.frame_gaps));
            stats.receiver_input_drops = stats
                .receiver_input_drops
                .max(i64::from(feedback.input_drops));
            stats.receiver_incomplete_aus = stats
                .receiver_incomplete_aus
                .max(i64::from(feedback.incomplete_aus));
            stats.receiver_stale_frames = stats
                .receiver_stale_frames
                .max(i64::from(feedback.stale_frames));
            stats.receiver_stale_input_drops = feedback.stale_input_drops.map(i64::from);
            if let Some(discards) = feedback.output_burst_discards {
                stats.receiver_output_burst_discards = stats
                    .receiver_output_burst_discards
                    .max(i64::from(discards));
            }
            stats.receiver_rtt_ms = feedback.rtt_ms;
            stats.receiver_wire_ms = feedback.wire_ms;
            stats.rendered_fps = feedback.rendered_fps;
        }
        let mut window = session.adaptive_window.lock().unwrap();
        window.frame_gaps = window.frame_gaps.max(feedback.frame_gaps);
        window.incomplete_aus = window.incomplete_aus.max(feedback.incomplete_aus);
        window.stale_frames = window.stale_frames.max(feedback.stale_frames);
        window.rtt_ms = feedback.rtt_ms;
        *session.last_receiver_feedback.lock().unwrap() = Some(Instant::now());
        return;
    }
    match sequencer.accept(message) {
        InputDecision::Ignore => {}
        InputDecision::AckDuplicate(sequence) => {
            let enabled = session.input_gate.enabled();
            let _ = sender.send(&wire::input_ack(sequence, enabled));
        }
        InputDecision::Apply(event) => {
            if session.input_gate.enabled() {
                if let Some(injector) = &session.injector {
                    if let Err(error) = injector.lock().unwrap().apply(event) {
                        eprintln!("leftcar: linux input error: {error}");
                        set_session_error(session, error);
                    }
                }
            }
        }
        InputDecision::ApplyAndAck { sequence, event } => {
            if session.input_gate.enabled() {
                if let Some(injector) = &session.injector {
                    if let Err(error) = injector.lock().unwrap().apply(event) {
                        eprintln!("leftcar: linux input error: {error}");
                        set_session_error(session, error);
                    }
                }
            }
            let enabled = session.input_gate.enabled();
            let _ = sender.send(&wire::input_ack(sequence, enabled));
        }
    }
}

pub(crate) fn set_session_error(session: &LinuxSession, error: String) {
    session.stats.lock().unwrap().error = Some(error);
}

/// Terminate a running session whose viewer stopped emitting authenticated
/// traffic. Sends an LCT1 notice first so a still-live viewer closes its
/// window promptly, then flips the session to `error` so the control plane's
/// terminal-state GC releases the capture threads.
fn check_viewer_health(session: &Arc<LinuxSession>, started: Instant) {
    let last = session.last_viewer_contact_ms.load(Ordering::Acquire);
    let now_ms = started.elapsed().as_millis() as u64;
    if now_ms.saturating_sub(last) < VIEWER_CONTACT_TIMEOUT.as_millis() as u64 {
        return;
    }
    if session.stop.swap(true, Ordering::AcqRel) {
        return;
    }
    let _ = session
        .notice_sender
        .send_terminal(TerminationReason::Health);
    {
        let mut stats = session.stats.lock().unwrap();
        stats.state = "error".into();
        stats.error = Some("viewer connection lost (feedback timeout)".into());
    }
    let _ = release_all(&session.injector);
}

fn wall_clock_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis().min(u128::from(u64::MAX)) as u64)
        .unwrap_or(0)
}

// ---------------------------------------------------------------------------
// Capture → encode → packetize → send worker
// ---------------------------------------------------------------------------

/// Per-interval fps/kbps counters, mirroring the Windows worker's rollup.
struct FrameInterval {
    started: Instant,
    frames: u32,
    bytes: u64,
}

impl FrameInterval {
    fn new() -> Self {
        Self {
            started: Instant::now(),
            frames: 0,
            bytes: 0,
        }
    }
}

fn run_capture(
    sender: MediaSender,
    session: Arc<LinuxSession>,
    target_name: &str,
    width: u32,
    height: u32,
    fps: u32,
) -> Result<(), String> {
    if !width.is_multiple_of(2) || !height.is_multiple_of(2) {
        return Err("encoder dimensions must be even".into());
    }
    let _admission = session
        .access
        .lease
        .enter()
        .ok_or("source authorization revoked")?;
    // Re-resolve the granted output at the actual capture start so a stale
    // name from the control plane cannot stream the wrong screen (the same
    // identity re-check the WGC worker performs).
    let granted = session.access.source_id.clone();
    let resolved = source_target_name(&granted)?;
    if resolved != target_name {
        return Err("source display changed before capture; refresh sources".into());
    }
    let mut copier = ScreenCopier::new(target_name)?;
    drop(_admission);

    let starting_bitrate = session.stats.lock().unwrap().current_bitrate;
    let mut selection = encoder::create_video_encoder(width, height, fps, starting_bitrate)?;
    let codec = selection.meta.codec;
    // The control plane sizes the start target for H.264; HEVC reaches the
    // same picture with fewer bits, and the adaptive ladder starts from the
    // target the encoder actually runs at.
    let bitrate = initial_bitrate(width, height, fps, codec);
    selection.encoder.set_bitrate(bitrate)?;
    eprintln!(
        "{}",
        serde_json::json!({
            "event": "linux_encoder_selected",
            "schema": 1,
            "session_thread": std::thread::current().name(),
            "encoder_mode": selection.meta.mode,
            "encoder_id": selection.meta.id,
            "hardware": selection.meta.hardware,
            "preset": selection.meta.preset,
            "profile": selection.meta.profile,
            "codec": codec.name(),
            "intra_refresh": selection.meta.intra_refresh,
            "bitrate": bitrate,
            "fallback_reason": selection.fallback_reason,
        })
    );
    {
        let mut stats = session.stats.lock().unwrap();
        stats.encoder_mode = selection.meta.mode.into();
        stats.encoder_id = selection.meta.id.into();
        stats.encoder_hardware_accelerated = Some(selection.meta.hardware);
        stats.encoder_preset = selection.meta.preset.into();
        stats.encoder_profile = selection.meta.profile.into();
        stats.current_bitrate = bitrate;
    }
    let mut encoder = selection.encoder;
    let mut adaptive = AdaptiveController::new(adaptive_config(bitrate));
    session
        .fec_parity
        .store(adaptive.decision().fec_parity as u32, Ordering::Release);
    let started = Instant::now();
    let mut pacing = CapturePacing::new(bitrate, fps, &sender, started);
    let frame_period = Duration::from_nanos(1_000_000_000 / u64::from(fps.max(1)));
    let result = (|| -> Result<(), String> {
        let mut au_id = 0u16;
        let mut config_sent = false;
        let mut last_frame: Option<Instant> = None;
        let mut interval = FrameInterval::new();
        let mut baseline = AdaptiveBaseline::default();
        let mut next_frame_at = Instant::now();
        let mut next_adaptive_at = Instant::now();

        while !session.stop.load(Ordering::Acquire) {
            let capture_started = Instant::now();
            let frame = copier.capture()?;
            let capture_to_encode_us = capture_started.elapsed().as_micros() as u64;
            if session.force_keyframe.swap(false, Ordering::AcqRel) {
                encoder.force_keyframe()?;
            }
            let encode_started = Instant::now();
            let source =
                convert::BgraFrame::new(&frame.bgra, frame.width, frame.height, frame.stride)?;
            let output = encoder.encode(&source)?;
            let encode_us = encode_started.elapsed().as_micros() as u64;
            send_encoded_output(
                &sender,
                &session,
                started,
                output,
                selection.meta,
                capture_to_encode_us,
                encode_us,
                &mut config_sent,
                &mut au_id,
                &mut last_frame,
                &mut interval,
                &mut pacing,
            )?;
            if Instant::now() >= next_adaptive_at {
                next_adaptive_at = Instant::now() + ADAPTIVE_WINDOW;
                adaptive_tick(
                    &session,
                    encoder.as_mut(),
                    &mut pacing,
                    &mut adaptive,
                    &mut baseline,
                    fps,
                );
            }
            next_frame_at += frame_period;
            let now = Instant::now();
            if next_frame_at > now {
                std::thread::sleep(next_frame_at - now);
            } else {
                // Falling behind: drop the backlog so latency does not build.
                next_frame_at = now;
            }
        }
        Ok(())
    })();
    pacing.snapshot("final");
    if session.stop.load(Ordering::Acquire) {
        // A user/input-worker stop remains a normal stop, even if a pacing
        // boundary observed it while draining an AU.
        session.stats.lock().unwrap().state = "stopped".into();
        Ok(())
    } else {
        result
    }
}

/// Send one encoded access unit: configuration gating, fragmentation,
/// adaptive parity, pacing, retransmit-ring storage and per-AU stats.
#[allow(clippy::too_many_arguments)]
fn send_encoded_output(
    sender: &MediaSender,
    session: &LinuxSession,
    started: Instant,
    output: encoder::EncodedAu,
    meta: encoder::EncoderMeta,
    capture_to_encode_us: u64,
    encode_us: u64,
    config_sent: &mut bool,
    au_id: &mut u16,
    last_frame: &mut Option<Instant>,
    interval: &mut FrameInterval,
    pacing: &mut CapturePacing,
) -> Result<(), String> {
    if session.stats.lock().unwrap().first_capture_ms == 0 {
        session.stats.lock().unwrap().first_capture_ms = started.elapsed().as_millis() as u64;
    }
    if output.data.is_empty() {
        // openh264 emitted no AU for this frame (rate-control internal); the
        // capture loop continues and a forced keyframe re-arms if one was set.
        return Ok(());
    }
    let codec = meta.codec;
    let Some(annex_b) = wire::normalize_annexb(&output.data) else {
        return Err("encoder emitted a malformed access unit".into());
    };
    let mut config_packet = None;
    let parameter_sets = codec.parameter_sets(&annex_b);
    // The wire gate and the viewer's recovery gate agree on what a keyframe
    // is: a random-access NAL, never a merely all-intra picture.
    let keyframe = codec.random_access(&annex_b);
    debug_assert_eq!(
        keyframe, output.keyframe,
        "the encoder's keyframe flag must match the bitstream's random-access NAL"
    );
    if (!*config_sent || keyframe) && !parameter_sets.is_empty() {
        config_packet = wire::codec_config_datagram(codec, &parameter_sets);
    }
    // Do not send an undecodable access unit before the parameter sets are known.
    if !*config_sent && config_packet.is_none() {
        session.force_keyframe.store(true, Ordering::Release);
        return Ok(());
    }
    // Session capabilities ride with every configuration packet, so a decoder
    // that re-joins mid-stream sees them without extra state on either side.
    let session_info_packet = (config_packet.is_some() && meta.intra_refresh)
        .then(|| wire::session_info_datagram(wire::SESSION_INFO_INTRA_REFRESH));
    *au_id = au_id.wrapping_add(1);
    let wall_ms = wall_clock_ms();
    let datagrams =
        wire::media_datagrams_with_limit(*au_id, wall_ms, &annex_b, sender.plaintext_limit());
    if datagrams.is_empty() {
        return Err("encoded access unit exceeds Leftcar fragment limit".into());
    }
    let fragment_count = datagrams.len();
    let parity_level = session.fec_parity.load(Ordering::Acquire) as usize;
    let parity_datagrams = crate::fec::parity_datagrams_for_media_with_parity(
        *au_id,
        wall_ms,
        &datagrams,
        parity_level,
    );
    let parity_count = parity_datagrams.len();
    let send_started = Instant::now();
    let mut packets = Vec::with_capacity(
        datagrams.len()
            + parity_datagrams.len()
            + usize::from(config_packet.is_some())
            + usize::from(session_info_packet.is_some()),
    );
    let has_config = config_packet.is_some();
    packets.extend(config_packet);
    packets.extend(session_info_packet);
    packets.extend(datagrams.iter().cloned());
    packets.extend(parity_datagrams);
    let before_bytes = pacing.policy.metrics().submitted_wire_bytes;
    let before_failures = pacing.policy.metrics().submission_failures;
    pacing.drain(sender, session, &packets, true)?;
    *config_sent |= has_config;
    let bytes = (pacing.policy.metrics().submitted_wire_bytes - before_bytes) as usize;
    let failed = (pacing.policy.metrics().submission_failures - before_failures) as usize;
    if failed == 0 {
        // Only fragments that left the socket are worth retransmitting.
        let mut ring = session.retransmit.lock().unwrap();
        let now = Instant::now();
        for packet in &datagrams {
            ring.store(packet, now);
        }
    }
    let send_us = send_started.elapsed().as_micros() as u64;
    interval.frames += 1;
    interval.bytes += bytes as u64;
    update_stats(
        session,
        started,
        last_frame.replace(Instant::now()),
        capture_to_encode_us,
        encode_us,
        send_us,
        bytes,
        *au_id,
        fragment_count,
        parity_count,
        packets.len(),
        bytes,
        keyframe,
    );
    if interval.started.elapsed() >= Duration::from_secs(1) {
        let elapsed = interval.started.elapsed().as_secs_f64();
        let mut stats = session.stats.lock().unwrap();
        stats.fps = (interval.frames as f64 / elapsed).round() as u32;
        stats.kbps = (interval.bytes as f64 * 8.0 / 1_000.0 / elapsed).round() as u32;
        interval.frames = 0;
        interval.bytes = 0;
        interval.started = Instant::now();
    }
    Ok(())
}

/// One adaptive window: fold the receiver's evidence and the pacer's own
/// outcome into a new bitrate / FEC level and apply it to the encoder and
/// the pacer.
#[allow(clippy::too_many_arguments)]
fn adaptive_tick(
    session: &LinuxSession,
    encoder: &mut dyn encoder::VideoEncoder,
    pacing: &mut CapturePacing,
    controller: &mut AdaptiveController,
    baseline: &mut AdaptiveBaseline,
    fps: u32,
) {
    let observation = {
        let mut window = session.adaptive_window.lock().unwrap();
        let observation = WindowObservation {
            incomplete_aus: window
                .incomplete_aus
                .saturating_sub(baseline.incomplete_aus),
            frame_gaps: window.frame_gaps.saturating_sub(baseline.frame_gaps),
            stale_frames: window.stale_frames.saturating_sub(baseline.stale_frames),
            retransmit_requests: std::mem::take(&mut window.retransmit_requests),
            send_failures: 0,
            rtt_ms: window.rtt_ms,
        };
        *baseline = AdaptiveBaseline {
            frame_gaps: window.frame_gaps,
            incomplete_aus: window.incomplete_aus,
            stale_frames: window.stale_frames,
        };
        observation
    };
    let decision = controller.observe(observation);
    apply_decision(
        session,
        encoder,
        pacing,
        controller.config().floor_bitrate,
        decision,
        fps,
    );
    eprintln!(
        "{}",
        serde_json::json!({
            "event": "linux_media_adaptive",
            "schema": 1,
            "session_thread": std::thread::current().name(),
            "reason": format!("{:?}", decision.reason),
            "bitrate": decision.bitrate,
            "fec_parity": decision.fec_parity,
            "rtt_ms": observation.rtt_ms,
            "incomplete_aus": observation.incomplete_aus,
            "frame_gaps": observation.frame_gaps,
            "stale_frames": observation.stale_frames,
            "retransmit_requests": observation.retransmit_requests,
        })
    );
}

fn apply_decision(
    session: &LinuxSession,
    encoder: &mut dyn encoder::VideoEncoder,
    pacing: &mut CapturePacing,
    floor_bitrate: u32,
    decision: AdaptiveDecision,
    fps: u32,
) {
    let mut stats = session.stats.lock().unwrap();
    let retransmit = session.retransmit.lock().unwrap().stats();
    let retransmit_failures = session
        .adaptive_window
        .lock()
        .unwrap()
        .retransmit_send_failures as i64;
    stats.udp_send_retries = retransmit.served_fragments as i64;
    stats.recovery_requests_suppressed = retransmit.missed_fragments as i64;
    stats.udp_send_failures =
        pacing.policy.metrics().submission_failures as i64 + retransmit_failures;
    let bitrate = if decision.bitrate != stats.current_bitrate {
        match encoder.set_bitrate(decision.bitrate) {
            // The pacer follows the rate the encoder actually runs at.
            Ok(()) => {
                stats.current_bitrate = decision.bitrate;
                decision.bitrate
            }
            Err(error) => {
                eprintln!("leftcar: linux bitrate change failed: {error}");
                stats.current_bitrate
            }
        }
    } else {
        stats.current_bitrate
    };
    pacing.policy.retune(bitrate, fps, decision.fec_parity);
    if bitrate <= floor_bitrate
        && matches!(
            decision.reason,
            crate::media_adaptive::AdaptiveReason::HardCut
                | crate::media_adaptive::AdaptiveReason::LossCut
                | crate::media_adaptive::AdaptiveReason::DelayCut
        )
    {
        stats.bitrate_floor_collapse_count += 1;
        stats.bitrate_floor_collapse_last_reason = format!("{:?}", decision.reason);
    }
    drop(stats);
    session
        .fec_parity
        .store(decision.fec_parity as u32, Ordering::Release);
}

#[allow(clippy::too_many_arguments)]
fn update_stats(
    session: &LinuxSession,
    started: Instant,
    previous_frame: Option<Instant>,
    capture_us: u64,
    encode_us: u64,
    send_us: u64,
    bytes: usize,
    au_id: u16,
    fragments: usize,
    parity: usize,
    datagrams: usize,
    au_bytes: usize,
    keyframe: bool,
) {
    let mut stats = session.stats.lock().unwrap();
    stats.state = "running".into();
    stats.frames += 1;
    stats.bytes += bytes as i64;
    stats.capture_to_encode_us = capture_us;
    stats.max_capture_to_encode_us = stats.max_capture_to_encode_us.max(capture_us);
    stats.capture_to_encode_p95_us = stats.capture_to_encode_p95_us.max(capture_us);
    stats.encode_output_us = encode_us;
    stats.max_encode_output_us = stats.max_encode_output_us.max(encode_us);
    stats.encode_output_p95_us = stats.encode_output_p95_us.max(encode_us);
    stats.send_block_us = send_us;
    stats.max_send_block_us = stats.max_send_block_us.max(send_us);
    stats.send_block_p95_us = stats.send_block_p95_us.max(send_us);
    if let Some(previous) = previous_frame {
        let interval = previous.elapsed().as_micros() as u64;
        stats.capture_interval_p95_us = stats.capture_interval_p95_us.max(interval);
    }
    stats.last_au_bytes = au_bytes as u64;
    stats.last_au_fragments = fragments as u32;
    stats.last_au_parity = parity as u32;
    stats.last_au_datagrams = datagrams as u32;
    stats.last_au_is_keyframe = keyframe;
    stats.sent_datagrams += datagrams as i64;
    stats.sent_parity_datagrams += parity as i64;
    let _ = au_id;
    if stats.first_encode_ms == 0 {
        stats.first_encode_ms = started.elapsed().as_millis() as u64;
    }
    if stats.first_send_ms == 0 {
        stats.first_send_ms = started.elapsed().as_millis() as u64;
    }
}

/// The capture worker owns one pacer for its whole lifetime. Other socket
/// traffic (input acknowledgements/notices) is not video and keeps its sender.
struct CapturePacing {
    policy: MediaPacer,
    started: Instant,
    last_snapshot: Instant,
    capture_id: u128,
}

impl CapturePacing {
    fn new(bitrate: u32, fps: u32, sender: &MediaSender, started: Instant) -> Self {
        Self {
            policy: MediaPacer::with_plaintext_limit(
                bitrate,
                fps,
                sender.is_tcp(),
                started.elapsed(),
                sender.plaintext_limit(),
            ),
            started,
            last_snapshot: Instant::now(),
            capture_id: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos(),
        }
    }

    fn drain(
        &mut self,
        sender: &MediaSender,
        session: &LinuxSession,
        packets: &[Vec<u8>],
        access_unit: bool,
    ) -> Result<(), String> {
        let mut io = LinuxDrain {
            sender,
            session,
            started: self.started,
        };
        let result = self.policy.drain(packets, access_unit, &mut io);
        if result.is_err() {
            self.snapshot("terminal");
        } else if self.last_snapshot.elapsed() >= Duration::from_secs(1) {
            self.snapshot("periodic");
        }
        result.map_err(|error| {
            format!(
                "Linux media drain terminated: {error:?}; cause={:?}",
                self.policy.metrics().terminal_cause
            )
        })
    }

    fn snapshot(&mut self, reason: &str) {
        eprintln!(
            "{}",
            serde_json::json!({
                "event": "linux_media_pacing",
                "schema": 1,
                "reason": reason,
                "capture_id": self.capture_id.to_string(),
                "session_thread": std::thread::current().name(),
                "counter_lifetime": "capture_worker_cumulative",
                "elapsed_us": self.started.elapsed().as_micros() as u64,
                "submission_mode": "bounded_ordinary",
                "transport_budget_bytes_per_second": self.policy.transport_bytes_per_second(),
                "terminal": self.policy.terminal(),
                "metrics": self.policy.metrics(),
            })
        );
        self.last_snapshot = Instant::now();
    }
}

struct LinuxDrain<'a> {
    sender: &'a MediaSender,
    session: &'a LinuxSession,
    started: Instant,
}

impl DrainIo for LinuxDrain<'_> {
    fn now(&self) -> Duration {
        self.started.elapsed()
    }
    fn wait(&mut self, duration: Duration) {
        std::thread::sleep(duration);
    }
    fn cancelled(&self) -> bool {
        self.session.stop.load(Ordering::Acquire)
    }
    fn prepare(&mut self, packet: &[u8]) -> std::io::Result<Vec<u8>> {
        self.sender.prepare(packet)
    }
    fn submit(&mut self, packet: &[u8]) -> std::io::Result<usize> {
        self.sender.submit_sealed(packet)
    }
}

fn initial_stats(width: u32, height: u32, fps: u32, codec: VideoCodec) -> StatsInfo {
    let bitrate = initial_bitrate(width, height, fps, codec);
    StatsInfo {
        frames: 0,
        bytes: 0,
        state: "starting_capture".into(),
        fps: 0,
        kbps: 0,
        fps_target: fps,
        encoder_experiment_diagnostics_available: false,
        encoder_experiment_requested: "auto".into(),
        encoder_experiment_applied: "auto".into(),
        encoder_experiment_fallback_reason: None,
        encoder_mode: "software".into(),
        encoder_id: "openh264".into(),
        encoder_hardware_accelerated: Some(false),
        encoder_preset: "lowComplexity".into(),
        encoder_profile: "baseline".into(),
        current_bitrate: bitrate,
        capture_backend: CAPTURE_BACKEND_ID.into(),
        media_transport: "udp".into(),
        ..StatsInfo::default()
    }
}

#[cfg(all(test, target_os = "linux"))]
mod stream_smoke {
    //! End-to-end host-side stream smoke against the live compositor:
    //! backend.start → wlr-screencopy → OpenH264 → wire/FEC/pacing → a local
    //! fake viewer that proves reachability, heartbeats, receives and unseals
    //! media, and terminates with BYE. Needs a running Wayland session, so it
    //! is #[ignore]d from ordinary `cargo test`:
    //!
    //! `LEFTCAR_STREAM_SMOKE=1 cargo test stream_smoke -- --ignored --nocapture`

    use super::*;
    use crate::source_grants::{CaptureAccess, SourceLease};
    use secure_channel::DatagramSealer;
    use std::net::UdpSocket;
    use std::sync::atomic::AtomicUsize;

    struct SmokeViewer {
        proof_done: bool,
        cfg_count: usize,
        au_ids: Vec<u16>,
        fragments: usize,
        host_addr: Option<SocketAddr>,
        /// BYE fires once this many distinct access units arrived.
        bye_after_aus: usize,
        bye_sent: bool,
    }

    #[test]
    #[ignore = "needs a live Wayland compositor (run under the session)"]
    fn captures_encodes_and_streams_to_a_local_viewer() {
        let outputs = wayland::list_outputs().expect("list outputs");
        let target = outputs.first().expect("at least one output").clone();
        let width = target.width.max(2) as u32;
        let height = target.height.max(2) as u32;
        let fps = 60u32;

        let mut media_key = [0u8; 32];
        secure_channel::random_bytes(&mut media_key);
        let keys = secure_channel::media_keys(&media_key);
        let viewer_opener = DatagramSealer::new(keys.s2c);
        let viewer_sealer = DatagramSealer::new(keys.c2s);

        let viewer_socket = UdpSocket::bind(("127.0.0.1", 0)).expect("bind viewer socket");
        viewer_socket
            .set_read_timeout(Some(Duration::from_millis(100)))
            .unwrap();
        let viewer_port = viewer_socket.local_addr().unwrap().port();

        let viewer = Arc::new(Mutex::new(SmokeViewer {
            proof_done: false,
            cfg_count: 0,
            au_ids: Vec::new(),
            fragments: 0,
            host_addr: None,
            bye_after_aus: 65,
            bye_sent: false,
        }));
        let stop_viewer = Arc::new(AtomicBool::new(false));
        let heartbeats = Arc::new(AtomicUsize::new(0));

        let viewer_thread = {
            let viewer = viewer.clone();
            let stop = stop_viewer.clone();
            let heartbeats = heartbeats.clone();
            std::thread::spawn(move || {
                let mut packet = [0u8; 65_535];
                let mut last_heartbeat = Instant::now();
                loop {
                    if stop.load(Ordering::Acquire) {
                        break;
                    }
                    if last_heartbeat.elapsed() >= Duration::from_millis(500) {
                        if let Some(host) = viewer.lock().unwrap().host_addr {
                            let _ = viewer_socket.send_to(
                                &viewer_sealer.seal(b"LCK1").expect("seal heartbeat"),
                                host,
                            );
                            heartbeats.fetch_add(1, Ordering::Relaxed);
                        }
                        last_heartbeat = Instant::now();
                    }
                    let Ok((size, source)) = viewer_socket.recv_from(&mut packet) else {
                        continue;
                    };
                    let Some(plaintext) = viewer_opener.open(&packet[..size]).ok() else {
                        continue;
                    };
                    let mut state = viewer.lock().unwrap();
                    state.host_addr = Some(source);
                    if plaintext.starts_with(b"LCH1") {
                        let _ = viewer_socket
                            .send_to(&viewer_sealer.seal(&plaintext).expect("seal proof"), source);
                        state.proof_done = true;
                    } else if plaintext.starts_with(b"CFG") || plaintext.starts_with(b"CF2") {
                        state.cfg_count += 1;
                    } else if plaintext.first() == Some(&b'G') {
                        // G | frag u16 BE | frag u16 BE | au_id u16 LE | magic
                        if plaintext.len() >= 7 {
                            let au_id = u16::from_le_bytes([plaintext[5], plaintext[6]]);
                            if state.au_ids.last() != Some(&au_id) {
                                state.au_ids.push(au_id);
                            }
                        }
                        state.fragments += 1;
                        if state.au_ids.len() >= state.bye_after_aus && !state.bye_sent {
                            let _ = viewer_socket
                                .send_to(&viewer_sealer.seal(b"BYE").expect("seal bye"), source);
                            state.bye_sent = true;
                        }
                    }
                }
            })
        };

        let backend = LinuxBackend::new().expect("backend construction");
        let access = CaptureAccess {
            revision: 1,
            source_id: format!("linux:output:{}", target.name),
            owner: "stream-smoke".into(),
            lease: Arc::new(SourceLease::default()),
        };
        let udp_stability = control_contract::udp_stability::AppliedUdpStability {
            requested: control_contract::udp_stability::UdpStabilityProfile::Auto,
            applied: control_contract::udp_stability::UdpStabilityProfile::Auto,
            burst_datagrams: 0,
            fec_parity_shards: 0,
            adaptive_pacing: false,
            fallback_reason: None,
        };
        let handle = backend
            .start(
                0,
                "127.0.0.1",
                viewer_port,
                width,
                height,
                fps,
                CAPTURE_BACKEND_ID,
                "udp",
                "interactive",
                EncoderExperiment::Auto,
                &udp_stability,
                &media_key,
                Some(&access),
            )
            .expect("backend start");

        // First frame must reach the wire quickly or the control plane would
        // fail the session (STARTUP_FIRST_FRAME_TIMEOUT is 5s).
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let stats = backend.stats(handle).expect("stats");
            if stats.first_send_ms > 0 && stats.frames >= 60 {
                break;
            }
            if Instant::now() > deadline {
                let viewer = viewer.lock().unwrap();
                panic!(
                    "stream did not produce 60 frames in time: frames={} state={:?} error={:?} \
                     proof={} cfg={} viewer_aus={} viewer_fragments={} heartbeats={}",
                    stats.frames,
                    stats.state,
                    stats.error,
                    viewer.proof_done,
                    viewer.cfg_count,
                    viewer.au_ids.len(),
                    viewer.fragments,
                    heartbeats.load(Ordering::Relaxed),
                );
            }
            std::thread::sleep(Duration::from_millis(100));
        }

        // Wait for the fake viewer's BYE, then the session must retire.
        let deadline = Instant::now() + Duration::from_secs(6);
        while !viewer.lock().unwrap().bye_sent && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(viewer.lock().unwrap().bye_sent, "viewer never reached BYE");
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let stats = backend.stats(handle).expect("stats after bye");
            if stats.state == "stopped" {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "session did not stop after BYE: state={:?} error={:?}",
                stats.state,
                stats.error
            );
            std::thread::sleep(Duration::from_millis(50));
        }

        // Snapshot under the lock, release it, then stop the viewer: joining
        // while holding the mutex would deadlock the viewer's own lock().
        let summary = {
            let viewer = viewer.lock().unwrap();
            let stats = backend.stats(handle).expect("final stats");
            assert!(viewer.proof_done, "reachability proof never completed");
            assert!(
                viewer.cfg_count >= 1,
                "no configuration datagram reached the viewer"
            );
            assert!(
                viewer.au_ids.len() >= 60,
                "viewer saw too few access units: {} ({} fragments)",
                viewer.au_ids.len(),
                viewer.fragments
            );
            // Access units must be sequential (wrap-tolerant): the viewer
            // decoder treats any other jump as reference-chain loss.
            for pair in viewer.au_ids.windows(2) {
                assert_eq!(
                    pair[0].wrapping_add(1),
                    pair[1],
                    "AU ids jumped: {:?}",
                    &viewer.au_ids[..viewer.au_ids.len().min(8)]
                );
            }
            assert!(stats.error.is_none(), "session errored: {:?}", stats.error);
            assert!(stats.fps > 0, "no fps rollup");
            (
                stats.frames,
                stats.fps,
                stats.kbps,
                viewer.cfg_count,
                viewer.au_ids.len(),
                stats.last_au_bytes,
            )
        };
        stop_viewer.store(true, Ordering::Release);
        viewer_thread.join().expect("viewer thread");
        eprintln!(
            "stream smoke ok: frames={} fps={} kbps={} cfg={} aus={} au_bytes_last={}",
            summary.0, summary.1, summary.2, summary.3, summary.4, summary.5
        );
    }
}

#[cfg(all(test, target_os = "linux"))]
mod recovery_smoke {
    //! Loss-path smoke against the live compositor: the same backend as the
    //! stream smoke, with a scripted viewer that asks for a retransmit
    //! (`NAK`), for a keyframe (`IDR`) and reports losses (`LCF1`), then
    //! checks what came back on the wire and in the session stats.
    //!
    //! `WAYLAND_DISPLAY=wayland-1 cargo test recovery_smoke -- --ignored --nocapture`

    use super::*;
    use crate::source_grants::{CaptureAccess, SourceLease};
    use secure_channel::DatagramSealer;
    use std::net::UdpSocket;
    use std::sync::mpsc;

    /// What the scripted viewer collected so far.
    #[derive(Clone, Debug, Default)]
    struct Seen {
        /// `1` for a legacy `CFG` packet, else the `CF2` codec id; 0 until
        /// a configuration packet arrived.
        codec: u8,
        config_packets: usize,
        session_info: Vec<u8>,
        /// Complete access units in arrival order.
        aus: Vec<(u16, Vec<u8>)>,
        /// A fragment index that arrived twice for one access unit.
        duplicates: usize,
    }

    enum Command {
        Nack(u16, Vec<u16>),
        Idr,
        Feedback(Vec<u8>),
        Snapshot(mpsc::Sender<Seen>),
        /// Send `BYE` from the viewer's own socket and leave the loop.
        Bye,
    }

    fn hevc(seen: &Seen) -> bool {
        seen.codec == 2
    }

    fn is_random_access(au: &[u8], hevc: bool) -> bool {
        let mut offset = 0;
        while offset + 4 <= au.len() {
            let prefix = if au[offset..].starts_with(&[0, 0, 0, 1]) {
                4
            } else if au[offset..].starts_with(&[0, 0, 1]) {
                3
            } else {
                offset += 1;
                continue;
            };
            let first = au[offset + prefix];
            let random_access = if hevc {
                matches!((first >> 1) & 0x3f, 19..=21)
            } else {
                first & 0x1f == 5
            };
            if random_access {
                return true;
            }
            offset += prefix;
        }
        false
    }

    fn feedback(incomplete_aus: u32) -> Vec<u8> {
        let mut packet = b"LCF1".to_vec();
        for value in [0u32, 0, incomplete_aus, 0] {
            packet.extend_from_slice(&value.to_be_bytes());
        }
        for value in [3u16, u16::MAX] {
            packet.extend_from_slice(&value.to_be_bytes());
        }
        for value in [0u32, 0] {
            packet.extend_from_slice(&value.to_be_bytes());
        }
        packet.extend_from_slice(&60u16.to_be_bytes());
        packet
    }

    #[test]
    #[ignore = "needs a live Wayland compositor (run under the session)"]
    fn serves_retransmits_real_idrs_and_cuts_the_rate_on_loss() {
        let outputs = wayland::list_outputs().expect("list outputs");
        let target = outputs.first().expect("at least one output").clone();
        let (width, height, fps) = (
            target.width.max(2) as u32,
            target.height.max(2) as u32,
            60u32,
        );

        let mut media_key = [0u8; 32];
        secure_channel::random_bytes(&mut media_key);
        let keys = secure_channel::media_keys(&media_key);
        let viewer_opener = DatagramSealer::new(keys.s2c);
        let viewer_sealer = DatagramSealer::new(keys.c2s);

        let viewer_socket = UdpSocket::bind(("127.0.0.1", 0)).expect("bind viewer socket");
        viewer_socket
            .set_read_timeout(Some(Duration::from_millis(20)))
            .unwrap();
        let viewer_port = viewer_socket.local_addr().unwrap().port();

        let (commands, command_source) = mpsc::channel::<Command>();
        let viewer_thread = std::thread::spawn(move || {
            let mut packet = [0u8; 65_535];
            let mut host: Option<SocketAddr> = None;
            let mut seen = Seen::default();
            let mut partial: HashMap<u16, HashMap<u16, Vec<u8>>> = HashMap::new();
            // Every fragment index ever seen, so a retransmit of an already
            // complete access unit still counts as a duplicate.
            let mut received: std::collections::HashSet<(u16, u16)> = Default::default();
            let mut last_heartbeat = Instant::now();
            loop {
                while let Ok(command) = command_source.try_recv() {
                    match command {
                        Command::Snapshot(reply) => {
                            let _ = reply.send(seen.clone());
                        }
                        Command::Bye => {
                            if let Some(host) = host {
                                if let Ok(sealed) = viewer_sealer.seal(b"BYE") {
                                    let _ = viewer_socket.send_to(&sealed, host);
                                }
                            }
                            return;
                        }
                        command => {
                            if let Some(host) = host {
                                let body = match command {
                                    Command::Nack(au_id, indexes) => {
                                        let mut body = b"NAK".to_vec();
                                        body.extend_from_slice(&au_id.to_le_bytes());
                                        body.push(indexes.len() as u8);
                                        for index in indexes {
                                            body.extend_from_slice(&index.to_le_bytes());
                                        }
                                        body
                                    }
                                    Command::Idr => b"IDR".to_vec(),
                                    Command::Feedback(body) => body,
                                    Command::Snapshot(_) | Command::Bye => unreachable!(),
                                };
                                if let Ok(sealed) = viewer_sealer.seal(&body) {
                                    let _ = viewer_socket.send_to(&sealed, host);
                                }
                            }
                        }
                    }
                }
                if last_heartbeat.elapsed() >= Duration::from_millis(250) {
                    if let Some(host) = host {
                        let _ = viewer_socket
                            .send_to(&viewer_sealer.seal(b"LCK1").expect("seal heartbeat"), host);
                    }
                    last_heartbeat = Instant::now();
                }
                let Ok((size, source)) = viewer_socket.recv_from(&mut packet) else {
                    continue;
                };
                let Some(plaintext) = viewer_opener.open(&packet[..size]).ok() else {
                    continue;
                };
                host = Some(source);
                if plaintext.starts_with(b"LCH1") {
                    let _ = viewer_socket
                        .send_to(&viewer_sealer.seal(&plaintext).expect("seal proof"), source);
                } else if plaintext.starts_with(b"CFG") {
                    seen.codec = 1;
                    seen.config_packets += 1;
                } else if plaintext.starts_with(b"CF2") {
                    seen.codec = plaintext[3];
                    seen.config_packets += 1;
                } else if plaintext.starts_with(b"LSI1") {
                    seen.session_info = plaintext.clone();
                } else if plaintext.first() == Some(&b'G') && plaintext.len() > 17 {
                    let index = u16::from_be_bytes([plaintext[1], plaintext[2]]);
                    let count = u16::from_be_bytes([plaintext[3], plaintext[4]]);
                    let au_id = u16::from_le_bytes([plaintext[5], plaintext[6]]);
                    let payload = plaintext[17..].to_vec();
                    if !received.insert((au_id, index)) {
                        seen.duplicates += 1;
                        continue;
                    }
                    let fragments = partial.entry(au_id).or_default();
                    let _ = fragments.insert(index, payload);
                    if fragments.len() == usize::from(count) {
                        let mut au = Vec::new();
                        for index in 0..count {
                            au.extend_from_slice(&fragments.remove(&index).unwrap());
                        }
                        partial.remove(&au_id);
                        seen.aus.push((au_id, au));
                    }
                }
            }
        });

        let backend = LinuxBackend::new().expect("backend construction");
        let access = CaptureAccess {
            revision: 1,
            source_id: format!("linux:output:{}", target.name),
            owner: "recovery-smoke".into(),
            lease: Arc::new(SourceLease::default()),
        };
        let udp_stability = AppliedUdpStability {
            requested: control_contract::udp_stability::UdpStabilityProfile::Auto,
            applied: control_contract::udp_stability::UdpStabilityProfile::Auto,
            burst_datagrams: 0,
            fec_parity_shards: 0,
            adaptive_pacing: false,
            fallback_reason: None,
        };
        let handle = backend
            .start(
                0,
                "127.0.0.1",
                viewer_port,
                width,
                height,
                fps,
                CAPTURE_BACKEND_ID,
                "udp",
                "interactive",
                EncoderExperiment::Auto,
                &udp_stability,
                &media_key,
                Some(&access),
            )
            .expect("backend start");

        let wait_frames = |minimum: i64, millis: u64| {
            let deadline = Instant::now() + Duration::from_millis(millis);
            loop {
                let stats = backend.stats(handle).expect("stats");
                if stats.frames >= minimum || Instant::now() > deadline {
                    return stats;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        };
        let snapshot = || {
            let (reply, receive) = mpsc::channel();
            commands
                .send(Command::Snapshot(reply))
                .expect("viewer alive");
            receive
                .recv_timeout(Duration::from_secs(2))
                .expect("snapshot")
        };

        let started = wait_frames(30, 10_000);
        assert!(started.frames >= 30, "stream did not start: {started:?}");
        assert_eq!(
            started.encoder_hardware_accelerated,
            Some(true),
            "hardware encoder expected on this machine: {started:?}"
        );
        let initial_bitrate = started.current_bitrate;
        let seen = snapshot();
        let hevc = hevc(&seen);
        assert_eq!(
            seen.codec,
            if hevc { 2 } else { 1 },
            "config packet codec disagrees with the access unit shape for {}",
            started.encoder_id
        );
        assert!(seen.config_packets >= 1, "no configuration packet");
        assert!(
            is_random_access(&seen.aus[0].1, hevc),
            "the first access unit must be random access"
        );
        // The session-info packet rides with the configuration packet exactly
        // when the host opted into intra refresh (LEFTCAR_LINUX_INTRA_REFRESH).
        let intra_refresh =
            std::env::var("LEFTCAR_LINUX_INTRA_REFRESH").is_ok_and(|value| value == "1");
        assert_eq!(
            seen.session_info,
            if intra_refresh {
                wire::session_info_datagram(wire::SESSION_INFO_INTRA_REFRESH)
            } else {
                Vec::new()
            },
            "session capabilities must mirror the encoder's intra-refresh mode"
        );
        println!("recovery smoke: intra_refresh={intra_refresh}");
        println!(
            "recovery smoke: encoder={} profile={} codec={} initial_bitrate={initial_bitrate} first_au_bytes={}",
            started.encoder_id,
            started.encoder_profile,
            seen.codec,
            seen.aus[0].1.len()
        );

        // 1. A retransmit request for an older access unit is answered with
        //    the same plaintext (the viewer counts the duplicate).
        let (old_id, _) = *seen.aus.iter().rev().nth(5).expect("older AU");
        commands
            .send(Command::Nack(old_id, vec![0]))
            .expect("viewer alive");
        let before_idr = wait_frames(started.frames + 10, 3_000);
        let seen = snapshot();
        println!(
            "recovery smoke: nack for AU {old_id} -> retransmits={} misses={} duplicates_on_viewer={}",
            before_idr.udp_send_retries, before_idr.recovery_requests_suppressed, seen.duplicates
        );
        assert!(
            before_idr.udp_send_retries >= 1,
            "the NAK was not answered: {before_idr:?}"
        );
        assert!(
            seen.duplicates >= 1,
            "the viewer did not receive the retransmitted fragment"
        );

        // 2. An explicit keyframe request must produce a real IDR.
        let aus_before = seen.aus.len();
        commands.send(Command::Idr).expect("viewer alive");
        let after_idr = wait_frames(before_idr.frames + 12, 4_000);
        assert!(
            after_idr.frames > before_idr.frames,
            "stream stalled after the IDR request: {before_idr:?} -> {after_idr:?}"
        );
        assert!(
            after_idr.recovery_keyframes >= 1,
            "IDR request was not counted: {after_idr:?}"
        );
        let seen = snapshot();
        let idr_aus = seen.aus[aus_before..]
            .iter()
            .filter(|(_, au)| is_random_access(au, hevc))
            .count();
        assert!(
            idr_aus >= 1,
            "no random-access access unit after the IDR request (types {:?})",
            seen.aus[aus_before..]
                .iter()
                .map(|(_, au)| au[4] >> 1)
                .collect::<Vec<_>>()
        );
        assert!(
            seen.config_packets >= 2,
            "a recovery keyframe must re-send the configuration packet: {}",
            seen.config_packets
        );

        // 3. Sustained loss reports cut the rate (two lossy windows, -20%
        //    each). FEC parity is asserted by the unit tests; on a static
        //    desktop most access units are single-fragment and carry none.
        for step in 1..=9u32 {
            let _ = commands.send(Command::Feedback(feedback(step)));
            std::thread::sleep(Duration::from_millis(400));
        }
        let adapted = wait_frames(after_idr.frames + 5, 4_000);
        println!(
            "recovery smoke: bitrate {initial_bitrate} -> {} retransmits={} misses={}",
            adapted.current_bitrate, adapted.udp_send_retries, adapted.recovery_requests_suppressed
        );
        assert!(
            adapted.current_bitrate <= initial_bitrate * 80 / 100,
            "sustained loss must cut the bitrate: {initial_bitrate} -> {}",
            adapted.current_bitrate
        );
        assert_eq!(
            adapted.encoder_id, started.encoder_id,
            "the codec never changes mid-stream"
        );

        // BYE from the viewer's own socket retires the session.
        commands.send(Command::Bye).expect("viewer alive");
        let deadline = Instant::now() + Duration::from_secs(6);
        loop {
            let stats = backend.stats(handle).expect("stats after bye");
            if stats.state == "stopped" {
                assert!(stats.error.is_none(), "session errored: {stats:?}");
                break;
            }
            assert!(
                Instant::now() < deadline,
                "session did not stop after BYE: {stats:?}"
            );
            std::thread::sleep(Duration::from_millis(50));
        }
        viewer_thread.join().expect("viewer thread");
    }
}
