use super::super::*;
use super::SingleRendererLaunch;
use crate::audio_protocol::{audio_stream_command, SystemAudioDelivery};
use crate::cursor_protocol::{cursor_stream_command, CursorStreamDelivery};

pub(super) fn spawn(launch: SingleRendererLaunch) {
    std::thread::spawn(move || run(launch));
}

fn terminate_locally(control: &RendererControl, reason: i8, label: &str) {
    let retained_reason = control.record_termination_reason(reason);
    log_info!(
        "locally terminating stream: requestedReason={reason} retainedReason={retained_reason} ({label})"
    );
    control.send_bye.store(false, Ordering::SeqCst);
    control.stop.store(true, Ordering::SeqCst);
}

fn sync_cursor_stream(
    control: &RendererControl,
    socket: &std::net::UdpSocket,
    peer: std::net::SocketAddr,
    crypto: &crate::media_crypto::SharedMediaCrypto,
    delivery: &mut CursorStreamDelivery,
) {
    let requested = control.cursor_requested.load(Ordering::SeqCst);
    let now_us = monotonic_us();
    if !delivery.needs_send(requested, now_us) {
        return;
    }
    if delivery.state_changed(requested) {
        control
            .cursor_active
            .store(if requested { 0 } else { -1 }, Ordering::SeqCst);
    }
    // LCDON/LCDOFF are idempotent. Record every local attempt (including a
    // socket error) to avoid a busy retry loop, then refresh periodically so
    // a datagram lost after send_to succeeds is eventually healed.
    let _ = send_viewer_command(socket, peer, cursor_stream_command(requested), crypto);
    delivery.record_attempt(requested, now_us);
}

fn sync_audio_stream(
    control: &RendererControl,
    socket: &std::net::UdpSocket,
    peer: std::net::SocketAddr,
    crypto: &crate::media_crypto::SharedMediaCrypto,
    delivery: &mut SystemAudioDelivery,
) {
    let requested = control.audio_requested.load(Ordering::SeqCst);
    let now_us = monotonic_us();
    if !delivery.needs_send(requested, now_us) {
        return;
    }
    // SNDON/SNDOFF are idempotent, exactly like the cursor commands: every
    // attempt is recorded to avoid a busy retry loop, and the 1s cadence
    // heals a datagram lost after send_to succeeds.
    let _ = send_viewer_command(socket, peer, audio_stream_command(requested), crypto);
    if !control.input_language_supported.load(Ordering::SeqCst) {
        let _ = send_viewer_command(socket, peer, b"LCL?", crypto);
    }
    if requested {
        let _ = send_viewer_command(
            socket,
            peer,
            crate::audio_protocol::audio_codec_command(
                control.audio_opus_requested.load(Ordering::SeqCst),
            ),
            crypto,
        );
    }
    delivery.record_attempt(requested, now_us);
}

struct RenderHealthRuntime<'a> {
    control_socket: &'a std::net::UdpSocket,
    host_peer: Option<std::net::SocketAddr>,
    crypto: &'a crate::media_crypto::SharedMediaCrypto,
    control: &'a RendererControl,
    decoder: &'a mut Option<viewer_decoder::AndroidDecoder>,
    codec_config: &'a mut Option<viewer_decoder::CodecConfig>,
    awaiting_keyframe: &'a mut bool,
    reassembler: &'a mut FrameReassembler,
    frame_sequencer: &'a mut CompletedFrameSequencer,
    fec_groups: &'a mut HashMap<(u16, u16), FecGroup>,
    fec_group_order: &'a mut VecDeque<(u16, u16)>,
    completed_fec_groups: &'a mut CompletedFecGroups,
    last_frame_id: &'a mut Option<u16>,
    aus: &'a mut u64,
    recovery_gate: &'a mut RecoveryRequestGate,
}

impl RenderHealthRuntime<'_> {
    fn evaluate(mut self, render_health: &mut RenderHealthState, completed_access_units: u64) {
        let rendered_frames = self.control.rendered_frames.load(Ordering::Relaxed);
        match render_health.observe(
            std::time::Instant::now(),
            completed_access_units,
            rendered_frames,
        ) {
            RenderHealthAction::None => {}
            RenderHealthAction::RequestIdr => self.request_idr(),
            RenderHealthAction::RebuildDecoder => {
                reset_decoder(
                    &mut *self.decoder,
                    &mut *self.codec_config,
                    &mut *self.awaiting_keyframe,
                    self.control,
                );
                self.reassembler.clear();
                self.frame_sequencer.clear();
                self.fec_groups.clear();
                self.fec_group_order.clear();
                self.completed_fec_groups.clear();
                *self.last_frame_id = None;
                *self.aus = 0;
                self.request_idr();
            }
            RenderHealthAction::TerminateRenderStalled => terminate_locally(
                self.control,
                crate::LOCAL_TERMINATION_RENDER_STALLED,
                "render stalled",
            ),
        }
    }

    fn request_idr(&mut self) {
        if let Some(peer) = self.host_peer {
            request_idr_debounced(
                self.control_socket,
                peer,
                self.crypto,
                self.recovery_gate,
                self.control,
            );
        }
    }
}

enum ControlSocketMode {
    /// Direct UDP: send control/input/feedback/probes from the bound media
    /// socket's local port so stateful firewalls (ufw/NAT) admit replies on
    /// the established 4-tuple. Replies arrive on the media socket and are
    /// dispatched to `consume_viewer_response`.
    SharedMedia,
    /// Local TCP/USB bridge: keep a dedicated non-blocking loopback socket.
    Dedicated(std::net::UdpSocket),
}

impl ControlSocketMode {
    fn send_socket<'a>(&'a self, media: &'a std::net::UdpSocket) -> &'a std::net::UdpSocket {
        match self {
            Self::SharedMedia => media,
            Self::Dedicated(socket) => socket,
        }
    }

    fn dedicated(&self) -> Option<&std::net::UdpSocket> {
        match self {
            Self::SharedMedia => None,
            Self::Dedicated(socket) => Some(socket),
        }
    }
}

fn run(launch: SingleRendererLaunch) {
    let SingleRendererLaunch {
        instance_str,
        mut window_handle,
        port,
        expected_host,
        width,
        height,
        fps,
        tcp_bridge,
        tcp_control_addr,
        prepared_receiver,
        control_clone,
    } = launch;
    // Keep the TCP bridge alive for the lifetime of the renderer. It is
    // intentionally independent from Surface creation so Host can finish
    // the TCP reachability proof before the Activity attaches.
    let mut tcp_bridge = tcp_bridge;
    let (socket, crypto, prepared_peer, mut prepared_backlog) = match prepared_receiver {
        Some(prepared) => match prepared.into_socket_media_crypto_and_backlog() {
            Ok((socket, crypto, peer, backlog)) => {
                log_info!(
                    "claimed prepared UDP listener on port {port} (backlog {} datagrams)",
                    backlog.len()
                );
                take_media_crypto(port);
                (socket, crypto, peer, backlog)
            }
            Err(error) => {
                log_info!("FAILED to claim prepared UDP port {port}: {error}");
                remove_renderer_if_current(&instance_str, &control_clone);
                control_clone.finished.store(true, Ordering::SeqCst);
                return;
            }
        },
        None => {
            // No prepared listener (direct rebind path): the session crypto
            // registered at prepare time still drives the sealed sends.
            let Some(crypto) = take_media_crypto(port) else {
                log_info!("no session media crypto registered for port {port}");
                remove_renderer_if_current(&instance_str, &control_clone);
                control_clone.finished.store(true, Ordering::SeqCst);
                return;
            };
            match std::net::UdpSocket::bind(format!("0.0.0.0:{port}")) {
                Ok(socket) => (socket, crypto, None, std::collections::VecDeque::new()),
                Err(e) => {
                    log_info!("FAILED to bind UDP listener on 0.0.0.0:{}: {}", port, e);
                    remove_renderer_if_current(&instance_str, &control_clone);
                    control_clone.finished.store(true, Ordering::SeqCst);
                    return;
                }
            }
        }
    };
    let control_mode = if tcp_control_addr.is_some() {
        let dedicated = match std::net::UdpSocket::bind("0.0.0.0:0") {
            Ok(socket) => socket,
            Err(error) => {
                log_info!("FAILED to bind dedicated UDP control socket: {error}");
                remove_renderer_if_current(&instance_str, &control_clone);
                control_clone.finished.store(true, Ordering::SeqCst);
                return;
            }
        };
        ControlSocketMode::Dedicated(dedicated)
    } else {
        ControlSocketMode::SharedMedia
    };
    configure_single_session_sockets(&socket, control_mode.dedicated());
    let control_socket = control_mode.send_socket(&socket);
    log_info!(
        "UDP listening on port {} (accepting media only from {expected_host})",
        port
    );
    let mut recovery_gate = RecoveryRequestGate::default();
    let mut cursor_delivery = CursorStreamDelivery::default();
    let mut audio_delivery = SystemAudioDelivery::default();
    if let Some(peer) = tcp_control_addr {
        // A longer TCP GOP must not introduce a startup deadlock: the
        // renderer may attach after the Host's first IDR was already
        // consumed by the preflight listener. Send the sealed recovery
        // request directly into the bridge before any media datagram
        // establishes host_peer. Register it in the same gate used by the
        // LCH1/first-packet paths so startup cannot emit duplicate IDR
        // requests and create a false initial frame gap.
        if crypto.is_established() && recovery_gate.should_request(std::time::Instant::now()) {
            request_idr(control_socket, peer, &crypto);
            log_info!("requested initial IDR through TCP media bridge at {peer}");
        }
    } else if let Some(peer) = prepared_peer {
        if crypto.is_established() && recovery_gate.should_request(std::time::Instant::now()) {
            request_idr(control_socket, peer, &crypto);
            log_info!("requested initial IDR from prepared UDP host at {peer}");
        }
    }
    let mut buf = vec![0u8; 2_048];
    let mut media_buffers = [[0u8; crate::media_datagram::MEDIA_BUFFER_BYTES]; MEDIA_BATCH_SIZE];
    let mut control_buf = vec![0u8; 512];
    // The preflight sealed challenge has already authenticated this
    // endpoint. Seed both control paths so the cloned input worker and
    // socket loop remain live while the media plane is intentionally silent.
    let initial_control = initial_control_state(tcp_control_addr, prepared_peer, &crypto);
    let mut host_peer = initial_control.host_peer;
    let input_endpoint: InputEndpoint =
        std::sync::Arc::new(std::sync::Mutex::new(initial_control.input_endpoint));
    let input_worker = match control_socket.try_clone() {
        Ok(worker_socket) => Some(spawn_input_worker(
            worker_socket,
            input_endpoint.clone(),
            control_clone.clone(),
        )),
        Err(error) => {
            log_info!("failed to clone input socket; input stays on media loop: {error}");
            None
        }
    };
    let mut reassembler = FrameReassembler::default();
    let mut frame_sequencer = CompletedFrameSequencer::default();
    let mut fec_groups: HashMap<(u16, u16), FecGroup> = HashMap::new();
    let mut fec_group_order = VecDeque::new();
    let mut completed_fec_groups = CompletedFecGroups::default();
    let mut codec_config: Option<viewer_decoder::CodecConfig> = None;
    let mut decoder: Option<viewer_decoder::AndroidDecoder> = None;
    let mut aus = 0u64;
    let mut completed_access_units = 0u64;
    let mut awaiting_keyframe = true;
    let mut last_frame_id: Option<u16> = None;
    let mut renderer_stats = RendererStats::default();
    let mut latency_probe_sequence = 0u32;
    // Selective retransmission (NACK/RTX) state: one request slot for the
    // blocked resequencer hole, plus the last counters echoed in the 1Hz log.
    let mut nack_requester = crate::media_datagram::NackRequester::default();
    let mut logged_nacks_sent = 0u64;
    let mut logged_nacks_healed = 0u64;
    let mut render_health = RenderHealthState::default();
    let mut control_health = ControlHealthState::default();
    let mut last_latency_probe = std::time::Instant::now() - LATENCY_PROBE_INTERVAL;
    let mut last_feedback_rendered_frames = 0u64;
    // First-loss fast feedback: presentation.rs increments frame_gaps for
    // every NEW network-loss event; the socket loop consumes that as a
    // one-shot "feedback needed soon" flag at the top of each iteration,
    // min-interval gated against loss-burst storms. The 1s probe-cycle tick
    // continues unchanged.
    let mut feedback_soon = false;
    let mut last_seen_frame_gaps = renderer_stats.frame_gaps;
    let mut immediate_feedback_last: Option<std::time::Instant> = None;
    // Host media arrived since the previous latency probe. Liveness evidence
    // for the control health gate: while media flows, probe loss is just
    // loss, not an unreachable peer.
    let mut media_since_probe = false;

    while !control_clone.stop.load(Ordering::Relaxed) {
        if control_clone.suspend.load(Ordering::SeqCst) {
            // MediaCodec must let go of the old ANativeWindow before
            // SurfaceHolder.surfaceDestroyed returns. Keep draining the
            // UDP socket while hidden: if the receiver stops reading, the
            // Host's bounded latest-frame queue overflows and degrades the
            // other visible stream even though this Surface is transient.
            reset_decoder(
                &mut decoder,
                &mut codec_config,
                &mut awaiting_keyframe,
                &control_clone,
            );
            reassembler.clear();
            frame_sequencer.clear();
            fec_groups.clear();
            fec_group_order.clear();
            completed_fec_groups.clear();
            // Buffered pre-claim media targets the detached Surface era and
            // the fresh IDR request below replaces it.
            prepared_backlog.clear();
            last_frame_id = None;
            render_health.rebase(
                completed_access_units,
                control_clone.rendered_frames.load(Ordering::Relaxed),
            );
            *input_endpoint.lock().unwrap() = None;
            control_clone.suspended.store(true, Ordering::SeqCst);
            let mut heartbeat_attempt = None;
            while control_clone.suspend.load(Ordering::SeqCst)
                && !control_clone.stop.load(Ordering::SeqCst)
            {
                if let Some(peer) = host_peer {
                    if crate::input_protocol::heartbeat_due(&mut heartbeat_attempt, monotonic_us())
                    {
                        let _ = send_viewer_command(
                            control_socket,
                            peer,
                            crate::input_protocol::HEARTBEAT_MAGIC,
                            &crypto,
                        );
                    }
                    // Focus release must still retry and receive its ACK while
                    // decoding is suspended, so held keys cannot survive a hide.
                    flush_input(control_socket, peer, &crypto, &control_clone);
                }
                if let Some(dedicated) = control_mode.dedicated() {
                    for _ in 0..4 {
                        let Ok((size, source)) = dedicated.recv_from(&mut buf) else {
                            break;
                        };
                        if !peer_allowed(Some(source), &expected_host) {
                            continue;
                        }
                        crate::renderer::control_ingress::consume_control_datagram(
                            &crypto,
                            &mut buf[..size],
                            |packet| {
                                consume_viewer_response(
                                    packet,
                                    &mut control_health,
                                    &control_clone,
                                    &mut renderer_stats,
                                )
                            },
                        );
                    }
                }
                if let Some(bridge) = tcp_bridge.as_ref() {
                    bridge.drain_media();
                }
                match socket.recv_from(&mut buf) {
                    Ok((received, peer)) if peer_allowed(Some(peer), &expected_host) => {
                        host_peer = Some(peer);
                        let packet = &buf[..received];
                        // Open before parsing: only a datagram sealed with
                        // the session key can be a host challenge.
                        // Video is disposable while hidden. Small sealed
                        // control packets still deliver Host termination/state.
                        if received <= 192 {
                            if let Some(plaintext) = crypto
                                .open(packet)
                                .or_else(|| crypto.open_challenge(packet))
                            {
                                if crate::prepared_udp::is_challenge(&plaintext) {
                                    crypto.establish();
                                    control_clone.input.lock().unwrap().reset_session();
                                    if let Some(reply) = crypto.seal(&plaintext) {
                                        let _ = socket.send_to(&reply, peer);
                                    }
                                } else {
                                    consume_viewer_response(
                                        &plaintext,
                                        &mut control_health,
                                        &control_clone,
                                        &mut renderer_stats,
                                    );
                                }
                            }
                        }
                        // Video/config packets are intentionally discarded
                        // until a replacement Surface requests a fresh IDR.
                    }
                    Ok((_received, peer)) => {
                        log_info!("rejected suspended media datagram from {peer}");
                    }
                    Err(ref error)
                        if error.kind() == std::io::ErrorKind::WouldBlock
                            || error.kind() == std::io::ErrorKind::TimedOut => {}
                    Err(error) => {
                        log_info!("UDP receive error while Surface detached: {error}");
                    }
                }
            }
            control_clone.suspended.store(false, Ordering::SeqCst);
            if control_clone.stop.load(Ordering::SeqCst) {
                break;
            }
            control_clone
                .resize_recovery_suppressed_until_us
                .store(0, Ordering::Relaxed);
            recovery_gate = RecoveryRequestGate::default();
            window_handle = control_clone
                .single_surface
                .lock()
                .unwrap()
                .as_ref()
                .map_or(window_handle, |surface| surface.window);
            control_health = ControlHealthState::default();
            last_latency_probe = std::time::Instant::now() - LATENCY_PROBE_INTERVAL;
            last_feedback_rendered_frames = control_clone.rendered_frames.load(Ordering::Relaxed);
            render_health.rebase(completed_access_units, last_feedback_rendered_frames);
            if let Some(peer) = host_peer {
                *input_endpoint.lock().unwrap() = Some((peer, Arc::clone(&crypto)));
                if crypto.is_established() {
                    request_idr(control_socket, peer, &crypto);
                    let _ = recovery_gate.should_request(std::time::Instant::now());
                } else {
                    request_idr_debounced(
                        control_socket,
                        peer,
                        &crypto,
                        &mut recovery_gate,
                        &control_clone,
                    );
                }
                sync_cursor_stream(
                    &control_clone,
                    control_socket,
                    peer,
                    &crypto,
                    &mut cursor_delivery,
                );
                sync_audio_stream(
                    &control_clone,
                    control_socket,
                    peer,
                    &crypto,
                    &mut audio_delivery,
                );
            }
            continue;
        }

        if let Some(Err(error)) = decoder
            .as_mut()
            .map(|decoder| drain_pending_output(decoder, &mut renderer_stats, &control_clone))
        {
            log_info!("decoder output poll failed: {error}");
            resync_decoder_after_frame_gap(&mut decoder, &mut awaiting_keyframe, &control_clone);
        }

        // A request suppressed by live resize must not be lost forever.
        // Retry from the render loop after the final geometry event; the
        // RecoveryRequestGate still coalesces this to one request per
        // cooldown until a keyframe arrives.
        if awaiting_keyframe {
            if let Some(peer) = host_peer {
                request_idr_debounced(
                    control_socket,
                    peer,
                    &crypto,
                    &mut recovery_gate,
                    &control_clone,
                );
            }
        }

        if let Some(peer) = host_peer {
            // Selective retransmit (NACK/RTX): when the resequencer is
            // blocked on an AU whose missing fragments are known, ask the
            // host once to re-send them and hold the reorder window open for
            // the bounded grace. Completion inside the grace avoids the
            // freeze entirely; expiry falls through to the unchanged gap
            // classification in present_completed_frames (which also means
            // the gated IDR request only fires after the grace).
            let network_rtt = control_clone.network_rtt_ms.load(Ordering::Relaxed);
            let nack_outcome = crate::media_datagram::tick_nack_requester(
                &mut nack_requester,
                &mut frame_sequencer,
                &reassembler,
                awaiting_keyframe,
                (network_rtt != LATENCY_UNKNOWN).then_some(network_rtt),
                std::time::Instant::now(),
                |body| {
                    send_viewer_command(control_socket, peer, body, &crypto);
                },
            );
            if nack_outcome.sent_messages > 0 {
                renderer_stats.nacks_sent = renderer_stats
                    .nacks_sent
                    .saturating_add(nack_outcome.sent_messages);
            }
            if nack_outcome.healed {
                renderer_stats.nacks_healed = renderer_stats.nacks_healed.saturating_add(1);
                log_info!(
                    "nack healed access unit id={:?}: retransmit completed inside the grace, no freeze",
                    nack_outcome.au_id
                );
            }
            // First-loss immediate receiver feedback (same socket as the 1s
            // tick; no new socket). Sent before the probe cycle so the Host
            // sees the loss signal without waiting out the tick.
            if renderer_stats.frame_gaps != last_seen_frame_gaps {
                last_seen_frame_gaps = renderer_stats.frame_gaps;
                feedback_soon = true;
            }
            if feedback_soon
                && crypto.is_established()
                && immediate_feedback_last.map_or(true, |sent| {
                    sent.elapsed() >= IMMEDIATE_FEEDBACK_MIN_INTERVAL
                })
            {
                feedback_soon = false;
                immediate_feedback_last = Some(std::time::Instant::now());
                let rendered_frames = control_clone.rendered_frames.load(Ordering::Relaxed);
                let elapsed_ms = last_latency_probe.elapsed().as_millis().max(1) as u64;
                let rendered_fps = rendered_fps_from_feedback(
                    rendered_frames,
                    last_feedback_rendered_frames,
                    elapsed_ms,
                );
                send_receiver_feedback(
                    control_socket,
                    peer,
                    &crypto,
                    &renderer_stats,
                    reassembler.incomplete_evictions(),
                    &control_clone,
                    rendered_fps,
                );
            }
            // Pointer samples run at 2x stream FPS (180Hz for 90fps) and
            // never wait behind the media socket's fragment queue.
            if input_worker.is_none() {
                flush_input(control_socket, peer, &crypto, &control_clone);
            }
            let probe_due =
                crypto.is_established() && last_latency_probe.elapsed() >= LATENCY_PROBE_INTERVAL;
            let next_probe_sequence = probe_due.then(|| latency_probe_sequence.wrapping_add(1));
            let media_since_previous_probe = if next_probe_sequence.is_some() {
                std::mem::take(&mut media_since_probe)
            } else {
                false
            };
            let control_health_action = run_control_probe_cycle(
                &mut control_health,
                next_probe_sequence,
                media_since_previous_probe,
                |control_health| {
                    let Some(dedicated) = control_mode.dedicated() else {
                        return;
                    };
                    loop {
                        match dedicated.recv_from(&mut control_buf) {
                            Ok((received, source)) if source == peer => {
                                let _ = crate::renderer::control_ingress::consume_control_datagram(
                                    &crypto,
                                    &mut control_buf[..received],
                                    |packet| {
                                        consume_viewer_response(
                                            packet,
                                            control_health,
                                            &control_clone,
                                            &mut renderer_stats,
                                        )
                                    },
                                );
                            }
                            Ok((_received, source)) => {
                                log_info!(
                                    "rejected control_clone datagram from unexpected peer {source}"
                                );
                            }
                            Err(ref error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                                break
                            }
                            Err(error) => {
                                log_info!("UDP control_clone receive error: {error}");
                                break;
                            }
                        }
                    }
                },
                |sequence| send_latency_probe(control_socket, peer, &crypto, sequence),
            );
            if control_clone.stop.load(Ordering::Relaxed) {
                continue;
            }
            if let Some(sequence) = next_probe_sequence {
                let feedback_now = std::time::Instant::now();
                let feedback_elapsed_ms = feedback_now
                    .duration_since(last_latency_probe)
                    .as_millis()
                    .max(1) as u64;
                latency_probe_sequence = sequence;
                if control_health_action == ControlHealthAction::TerminateHostUnreachable {
                    terminate_locally(
                        &control_clone,
                        crate::LOCAL_TERMINATION_HOST_UNREACHABLE,
                        "host unreachable",
                    );
                }
                let rendered_frames = control_clone.rendered_frames.load(Ordering::Relaxed);
                let rendered_fps = rendered_fps_from_feedback(
                    rendered_frames,
                    last_feedback_rendered_frames,
                    feedback_elapsed_ms,
                );
                last_feedback_rendered_frames = rendered_frames;
                if renderer_stats.nacks_sent != logged_nacks_sent
                    || renderer_stats.nacks_healed != logged_nacks_healed
                {
                    logged_nacks_sent = renderer_stats.nacks_sent;
                    logged_nacks_healed = renderer_stats.nacks_healed;
                    log_info!(
                        "nacks sent={} healed={} (selective retransmit, 1s tick)",
                        renderer_stats.nacks_sent,
                        renderer_stats.nacks_healed
                    );
                }
                send_receiver_feedback(
                    control_socket,
                    peer,
                    &crypto,
                    &renderer_stats,
                    reassembler.incomplete_evictions(),
                    &control_clone,
                    rendered_fps,
                );
                last_latency_probe = feedback_now;
                // A probe response that never arrives must decay the
                // smoothed estimates instead of freezing them: the host's
                // congestion controller reads these values via LCF1 and a
                // stale high RTT would hold the bitrate at its floor
                // forever.
                if let Some(last_response) = renderer_stats.last_probe_received {
                    if last_response.elapsed() >= PROBE_STALE_INTERVAL {
                        clear_stale_latency(&control_clone);
                    }
                }
            }
        }

        let batch = if let Some(bridge) = tcp_bridge.as_ref() {
            // TCP has already provided ordering and reliable delivery.
            // Do not convert its frames back into UDP: a large IDR burst
            // can overflow that local datagram queue even when the Wi-Fi
            // TCP connection itself has no loss.
            let packet = match bridge.recv_media_timeout(std::time::Duration::from_millis(2)) {
                Ok(Some(packet)) => packet,
                Ok(None) => {
                    RenderHealthRuntime {
                        control_socket: control_socket,
                        host_peer,
                        crypto: &crypto,
                        control: &control_clone,
                        decoder: &mut decoder,
                        codec_config: &mut codec_config,
                        awaiting_keyframe: &mut awaiting_keyframe,
                        reassembler: &mut reassembler,
                        frame_sequencer: &mut frame_sequencer,
                        fec_groups: &mut fec_groups,
                        fec_group_order: &mut fec_group_order,
                        completed_fec_groups: &mut completed_fec_groups,
                        last_frame_id: &mut last_frame_id,
                        aus: &mut aus,
                        recovery_gate: &mut recovery_gate,
                    }
                    .evaluate(&mut render_health, completed_access_units);
                    continue;
                }
                Err(error) => {
                    log_info!("TCP media bridge receive error: {error}");
                    control_clone.send_bye.store(false, Ordering::SeqCst);
                    control_clone.stop.store(true, Ordering::SeqCst);
                    continue;
                }
            };
            if packet.len() > crate::media_datagram::MEDIA_BUFFER_BYTES {
                log_info!(
                    "TCP media frame exceeds datagram capacity: {} bytes",
                    packet.len()
                );
                continue;
            }
            let Some(peer) = tcp_control_addr else {
                log_info!("TCP media frame arrived without a control_clone endpoint");
                continue;
            };
            let Some(peer) = sockaddr_in_for_addr(peer) else {
                log_info!("TCP media endpoint is not IPv4: {peer}");
                continue;
            };
            media_buffers[0][..packet.len()].copy_from_slice(&packet);
            let mut lengths = [0usize; MEDIA_BATCH_SIZE];
            lengths[0] = packet.len();
            let mut peers: [libc::sockaddr_in; MEDIA_BATCH_SIZE] = unsafe { std::mem::zeroed() };
            peers[0] = peer;
            MediaBatch {
                count: 1,
                lengths,
                peers,
            }
        } else if !prepared_backlog.is_empty() {
            // Pre-claim media the prepared listener buffered: drain it in
            // wire order before touching the socket so the Host's startup
            // IDR survives the renderer handoff.
            fill_batch_from_backlog(&mut prepared_backlog, prepared_peer, &mut media_buffers)
        } else {
            match recv_media_batch(&socket, &mut media_buffers) {
                Err(ref e)
                    if e.kind() == std::io::ErrorKind::WouldBlock
                        || e.kind() == std::io::ErrorKind::TimedOut =>
                {
                    if let Some(peer) = host_peer {
                        let mut expired_frames: [Option<(std::net::SocketAddr, FramePacket)>;
                            MEDIA_BATCH_SIZE] = std::array::from_fn(|_| None);
                        let mut expired_count = 0usize;
                        queue_expired_frames(
                            &mut frame_sequencer,
                            &mut expired_frames,
                            &mut expired_count,
                            peer,
                        );
                        if expired_count > 0 {
                            present_completed_frames(
                                expired_frames,
                                expired_count,
                                control_socket,
                                &crypto,
                                fps,
                                &control_clone,
                                &mut codec_config,
                                &mut decoder,
                                &mut aus,
                                &mut completed_access_units,
                                &mut renderer_stats,
                                &mut last_frame_id,
                                &mut awaiting_keyframe,
                                &mut recovery_gate,
                            );
                        }
                    }
                    RenderHealthRuntime {
                        control_socket: control_socket,
                        host_peer,
                        crypto: &crypto,
                        control: &control_clone,
                        decoder: &mut decoder,
                        codec_config: &mut codec_config,
                        awaiting_keyframe: &mut awaiting_keyframe,
                        reassembler: &mut reassembler,
                        frame_sequencer: &mut frame_sequencer,
                        fec_groups: &mut fec_groups,
                        fec_group_order: &mut fec_group_order,
                        completed_fec_groups: &mut completed_fec_groups,
                        last_frame_id: &mut last_frame_id,
                        aus: &mut aus,
                        recovery_gate: &mut recovery_gate,
                    }
                    .evaluate(&mut render_health, completed_access_units);
                    continue;
                }
                Err(e) => {
                    log_info!("UDP receive error: {e}");
                    continue;
                }
                Ok(batch) => batch,
            }
        };

        // A recvmmsg burst can complete more than one access unit. Keep
        // all completed AUs in this bounded, stack-backed batch and feed
        // them in wire order. The decoder already discards stale output
        // buffers at the Surface boundary; dropping here would turn a
        // recoverable scheduling burst into an artificial frame gap.
        let mut completed_frames: [Option<(std::net::SocketAddr, FramePacket)>; MEDIA_BATCH_SIZE] =
            std::array::from_fn(|_| None);
        let mut completed_count = 0usize;
        for (batch_index, media_buffer) in media_buffers.iter_mut().enumerate().take(batch.count) {
            let received = batch.lengths[batch_index];
            let Some(peer) = ipv4_socket_addr(&batch.peers[batch_index]) else {
                continue;
            };

            let Some(admitted) = crate::renderer::media_ingress::admit_media_datagram(
                &crypto,
                &mut media_buffer[..received],
                peer,
                &expected_host,
                &mut host_peer,
                Some(&mut media_since_probe),
            ) else {
                continue;
            };
            if admitted.peer_changed {
                log_info!("UDP sender active: {peer}");
                *input_endpoint.lock().unwrap() = Some((peer, Arc::clone(&crypto)));
                reassembler.clear();
                frame_sequencer.clear();
                fec_groups.clear();
                fec_group_order.clear();
                completed_fec_groups.clear();
                reset_decoder(
                    &mut decoder,
                    &mut codec_config,
                    &mut awaiting_keyframe,
                    &control_clone,
                );
                last_frame_id = None;
                aus = 0;
                render_health.rebase(
                    completed_access_units,
                    control_clone.rendered_frames.load(Ordering::Relaxed),
                );
                control_health = ControlHealthState::default();
                control_clone.input_enabled.store(-1, Ordering::SeqCst);
                control_clone
                    .network_rtt_ms
                    .store(LATENCY_UNKNOWN, Ordering::Relaxed);
                control_clone
                    .capture_to_decoder_ms
                    .store(LATENCY_UNKNOWN, Ordering::Relaxed);
                control_clone
                    .encode_to_decoder_ms
                    .store(LATENCY_UNKNOWN, Ordering::Relaxed);
                control_clone
                    .wire_to_decoder_ms
                    .store(LATENCY_UNKNOWN, Ordering::Relaxed);
                control_clone
                    .capture_to_surface_release_ms
                    .store(LATENCY_UNKNOWN, Ordering::Relaxed);
                renderer_stats.host_clock_offset_ms = None;
                if tcp_control_addr.is_none() {
                    recovery_gate = RecoveryRequestGate::default();
                    request_idr_debounced(
                        control_socket,
                        peer,
                        &crypto,
                        &mut recovery_gate,
                        &control_clone,
                    );
                }
            }

            let packet = admitted.plaintext;
            if let Some(challenge) = crate::prepared_udp::is_challenge_packet(packet) {
                crypto.establish();
                control_health = ControlHealthState::default();
                *input_endpoint.lock().unwrap() = Some((peer, Arc::clone(&crypto)));
                control_clone.input.lock().unwrap().reset_session();
                // Audio chunks from the replaced session must never play
                // into the new one.
                control_clone.audio.lock().unwrap().clear();
                // Capabilities belong to the host session that announces them.
                control_clone.intra_refresh.store(false, Ordering::Relaxed);
                // Drop any cursor state from a previous session so a
                // rebind cannot keep showing stale coordinates forever.
                control_clone.cursor_active.store(-1, Ordering::SeqCst);
                control_clone.cursor_sequence.store(0, Ordering::SeqCst);
                if let Some(reply) = crypto.seal(challenge) {
                    if let Err(error) = socket.send_to(&reply, peer) {
                        log_info!("failed to echo UDP reachability challenge: {error}");
                    } else {
                        log_info!("UDP reachability challenge verified for {peer}");
                    }
                }
                control_clone
                    .resize_recovery_suppressed_until_us
                    .store(0, Ordering::Relaxed);
                recovery_gate = RecoveryRequestGate::default();
                request_idr(control_socket, peer, &crypto);
                let _ = recovery_gate.should_request(std::time::Instant::now());
                cursor_delivery.reset();
                sync_cursor_stream(
                    &control_clone,
                    control_socket,
                    peer,
                    &crypto,
                    &mut cursor_delivery,
                );
                audio_delivery.reset();
                sync_audio_stream(
                    &control_clone,
                    control_socket,
                    peer,
                    &crypto,
                    &mut audio_delivery,
                );
                continue;
            }
            if consume_viewer_response(
                packet,
                &mut control_health,
                &control_clone,
                &mut renderer_stats,
            ) {
                continue;
            }
            if crate::audio_protocol::accept_audio_packet(
                packet,
                &mut control_clone.audio.lock().unwrap(),
            ) {
                control_clone.audio_available.notify_one();
                continue;
            }
            let network_rtt = control_clone.network_rtt_ms.load(Ordering::Relaxed);
            frame_sequencer.configure_nack_grace(
                !awaiting_keyframe,
                (network_rtt != LATENCY_UNKNOWN).then_some(network_rtt),
            );

            if queue_parity_packet(
                packet,
                peer,
                &mut fec_groups,
                &mut fec_group_order,
                &mut completed_fec_groups,
                &mut reassembler,
                &mut frame_sequencer,
                &mut completed_frames,
                &mut completed_count,
                &mut renderer_stats,
            ) {
                continue;
            }
            if let Some(next_config) = viewer_decoder::parse_codec_config(packet) {
                frame_sequencer.set_codec(next_config.codec);
            }
            if handle_codec_config_packet(
                packet,
                window_handle,
                width,
                height,
                fps,
                &mut decoder,
                &mut codec_config,
                &mut awaiting_keyframe,
            ) {
                continue;
            }

            queue_fragment_packet(
                packet,
                peer,
                &mut fec_groups,
                &mut fec_group_order,
                &mut completed_fec_groups,
                &mut reassembler,
                &mut frame_sequencer,
                &mut completed_frames,
                &mut completed_count,
                &mut renderer_stats,
            );
        }

        if let Some(peer) = host_peer {
            sync_cursor_stream(
                &control_clone,
                control_socket,
                peer,
                &crypto,
                &mut cursor_delivery,
            );
            sync_audio_stream(
                &control_clone,
                control_socket,
                peer,
                &crypto,
                &mut audio_delivery,
            );
        }

        present_completed_frames(
            completed_frames,
            completed_count,
            control_socket,
            &crypto,
            fps,
            &control_clone,
            &mut codec_config,
            &mut decoder,
            &mut aus,
            &mut completed_access_units,
            &mut renderer_stats,
            &mut last_frame_id,
            &mut awaiting_keyframe,
            &mut recovery_gate,
        );
        RenderHealthRuntime {
            control_socket: control_socket,
            host_peer,
            crypto: &crypto,
            control: &control_clone,
            decoder: &mut decoder,
            codec_config: &mut codec_config,
            awaiting_keyframe: &mut awaiting_keyframe,
            reassembler: &mut reassembler,
            frame_sequencer: &mut frame_sequencer,
            fec_groups: &mut fec_groups,
            fec_group_order: &mut fec_group_order,
            completed_fec_groups: &mut completed_fec_groups,
            last_frame_id: &mut last_frame_id,
            aus: &mut aus,
            recovery_gate: &mut recovery_gate,
        }
        .evaluate(&mut render_health, completed_access_units);
    }
    // A transient Surface destruction keeps the host session alive. BYE
    // is reserved for the Activity's final release.
    if control_clone.send_bye.load(Ordering::SeqCst) {
        if let Some(peer) = host_peer {
            control_clone
                .input
                .lock()
                .unwrap()
                .push(InputEvent::ReleaseAll);
            flush_input(control_socket, peer, &crypto, &control_clone);
            send_viewer_command(
                control_socket,
                peer,
                crate::media_datagram::COMMAND_BYE,
                &crypto,
            );
            log_info!("Sent stream close signal for instance {}", instance_str);
        }
    } else {
        log_info!(
            "Transient Surface detach for instance {}; host will reconnect",
            instance_str
        );
        // 같은 세션의 재바인드(포트로 워커 재실행)가 미디어 경로를 그대로
        // 물려받도록 반납한다: 크립토는 첫 클레임이 take로 소비하고, USB
        // 브리지는 Drop이 액세서리 리더까지 종료시킨다. 반납 없이는 재바인드가
        // "no session media crypto" 루프로 죽는다(세션 종료 시 JS의 cancel/stop
        // 경로가 다시 회수한다).
        crate::jni::rebind_media_crypto(port, &crypto);
        if let Some(bridge) = tcp_bridge.take() {
            crate::jni::return_media_bridge_for_rebind(port, bridge);
        }
    }
    if let Some(decoder) = decoder.as_mut() {
        decoder.stop();
    }
    *input_endpoint.lock().unwrap() = None;
    if let Some(worker) = input_worker {
        let _ = worker.join();
    }
    drop(decoder);
    drop(control_mode);
    drop(socket);
    control_clone.suspended.store(false, Ordering::SeqCst);
    remove_renderer_if_current(&instance_str, &control_clone);
    // Publish `finished` only after persisting any Host or local reason; callers
    // waiting to reuse this instance/port may clear the cache as soon as
    // they observe completion.
    control_clone.finished.store(true, Ordering::SeqCst);
    log_info!("Live stream renderer exiting for instance");
}
