use crate::{
    frames::Assembly,
    inputs::{Delivery, InputStep},
    peer::{Link, Packet},
    *,
};
use leftcar_viewer::{input_protocol as wire, media_datagram as dg};
use std::{
    collections::VecDeque,
    io,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

type Decoder = Box<dyn FrameDecoder>;
type DecJob = (AccessUnit, Option<DecoderConfig>, bool, u64);
fn unsupported(codec: VideoCodec) -> String {
    EngineError::UnsupportedCodec {
        codec: match codec {
            VideoCodec::Hevc => "HEVC",
            VideoCodec::H264 => "H.264",
        },
    }
    .to_string()
}
struct DecodeWorker {
    tx: mpsc::SyncSender<DecJob>,
    errors: mpsc::Receiver<((u64, u64), DecodeFailure)>,
    codecs: [bool; 2],
    worker: thread::JoinHandle<(Decoder, Result<(), DecodeFailure>)>,
}
impl DecodeWorker {
    fn new(mut decoder: Decoder, events: Events) -> Self {
        let (tx, rx) = mpsc::sync_channel::<DecJob>(3);
        let (errors_tx, errors) = mpsc::channel();
        let codecs = [
            decoder.supports(VideoCodec::H264),
            decoder.supports(VideoCodec::Hevc),
        ];
        let worker = thread::spawn(move || {
            let mut failed_at = None;
            for (au, cfg, reset, config_serial) in rx {
                if !events.current(au.generation) {
                    continue;
                }
                if failed_at.is_some_and(|(g, s)| {
                    g == au.generation && (s >= config_serial || cfg.is_none() || !au.keyframe)
                }) {
                    continue;
                }
                let result = if reset || failed_at.is_some() {
                    decoder.reset_checked()
                } else {
                    Ok(())
                };
                failed_at = None;
                match result.and_then(|()| decoder.decode_checked(&au, cfg.as_ref())) {
                    Ok(frames) => {
                        for mut frame in frames {
                            frame.generation = au.generation;
                            let _ = events.send(ViewerEvent::Frame(frame));
                        }
                    }
                    Err(e) => {
                        let fatal = !matches!(e, DecodeFailure::AccessUnit(_));
                        let _ = errors_tx.send(((au.generation, config_serial), e));
                        if fatal {
                            break;
                        }
                        failed_at = Some((au.generation, config_serial));
                    }
                }
            }
            let reset = decoder.reset_checked();
            (decoder, reset)
        });
        Self {
            tx,
            worker,
            errors,
            codecs,
        }
    }
    fn finish(self, failure: &mut Option<String>) -> Option<Decoder> {
        drop(self.tx);
        let (decoder, reset) = self
            .worker
            .join()
            .map_err(|_| {
                failure.get_or_insert_with(|| "decoder worker failed".into());
            })
            .ok()?;
        for (_, err) in self.errors {
            failure.get_or_insert(match err {
                DecodeFailure::Fatal(s) => s,
                DecodeFailure::Unsupported(codec) => unsupported(codec),
                DecodeFailure::AccessUnit(_) => continue,
            });
        }
        if let Err(err) = reset {
            failure.get_or_insert_with(|| err.to_string());
        }
        Some(decoder)
    }
}
pub(crate) struct MediaThread {
    pub thread: thread::JoinHandle<(String, Option<Decoder>)>,
}
struct Stream {
    link: Link,
    inputs: Inputs,
    events: Events,
    decoder: Option<DecodeWorker>,
    assembly: Assembly,
    config: Option<DecoderConfig>,
    generation: u64,
    config_serial: u64,
    await_config: bool,
    delivery: Delivery,
    buttons: u32,
    enabled: Option<bool>,
    stats: StreamStats,
    presented: u64,
    offset_ms: Option<i128>,
    wire_ms: Option<u16>,
    last_id: Option<u16>,
    last_au: Option<Instant>,
    first_au: Option<Instant>,
    last_media: Instant,
    start: Instant,
    last_feedback: Option<Instant>,
    last_gap_count: u32,
    heartbeat: Option<u64>,
    last_probe_ack: Option<u32>,
    seq: u32,
    unanswered: u32,
    recovery: dg::RecoveryRequestGate,
    need_key: bool,
    reset_decoder: bool,
}
impl MediaThread {
    pub fn spawn(
        handoff: (Link, VecDeque<Vec<u8>>),
        inputs: Inputs,
        fps: u32,
        events: Events,
        decoder: Option<Decoder>,
    ) -> Self {
        let (link, backlog) = handoff;
        let thread = thread::spawn(move || {
            let now = Instant::now();
            let (generation, _) = events.advance();
            let mut s = Stream {
                link,
                inputs,
                decoder: decoder.map(|d| DecodeWorker::new(d, events.clone())),
                events,
                assembly: Assembly::default(),
                config: None,
                generation,
                config_serial: 0,
                await_config: false,
                delivery: Delivery::new(fps),
                buttons: 0,
                enabled: None,
                stats: StreamStats::default(),
                presented: 0,
                offset_ms: None,
                wire_ms: None,
                last_id: None,
                last_au: None,
                first_au: None,
                last_media: now,
                start: now,
                last_feedback: None,
                last_gap_count: 0,
                heartbeat: None,
                last_probe_ack: None,
                seq: 0,
                unanswered: 0,
                recovery: dg::RecoveryRequestGate::default(),
                need_key: true,
                reset_decoder: true,
            };
            let mut failure = (|| -> Result<(), String> {
                for packet in backlog {
                    s.packet(&packet)?;
                }
                let mut buf = [0; dg::MEDIA_BUFFER_BYTES];
                loop {
                    let Some(batch) = s.inputs.take_ready(s.delivery.ready()) else {
                        return Ok(());
                    };
                    s.presented = s.presented.saturating_add(batch.presented);
                    if let Some(on) = batch.status {
                        s.status(on);
                    }
                    for e in batch.events {
                        s.input(e);
                    }
                    match s.link.socket.recv_from(&mut buf) {
                        Ok((n, src)) => match s.link.open(src, &mut buf[..n]) {
                            Packet::Data(p) => s.packet(p)?,
                            Packet::Ignore => {}
                            Packet::NewPeer => s.reproof(),
                        },
                        Err(e)
                            if matches!(
                                e.kind(),
                                io::ErrorKind::TimedOut
                                    | io::ErrorKind::WouldBlock
                                    | io::ErrorKind::Interrupted
                            ) => {}
                        Err(e) => return Err(e.to_string()),
                    };
                    s.tick()?;
                }
            })()
            .err();
            s.input(InputEvent::ReleaseAll);
            s.flush_input();
            drop(s.link);
            let decoder = s.decoder.take().and_then(|d| d.finish(&mut failure));
            let _ = s.events.send(ViewerEvent::Stats(s.stats));
            (failure.unwrap_or_else(|| "stopped".into()), decoder)
        });
        Self { thread }
    }
}
impl Stream {
    fn advance(&mut self) {
        let (generation, dropped) = self.events.advance();
        self.generation = generation;
        self.stats.au_event_drops += dropped;
        self.assembly = Assembly::default();
        self.last_id = None;
    }
    fn reproof(&mut self) {
        self.advance();
        self.config = None;
        self.need_key = true;
        self.reset_decoder = true;
        self.await_config = false;
        self.inputs.reproof();
        self.delivery.reset();
        self.buttons = 0;
        self.enabled = None;
        let _ = self
            .events
            .send(ViewerEvent::InputStatus { enabled: false });
        self.last_probe_ack = None;
        self.unanswered = 0;
        self.last_media = Instant::now();
        self.recovery = dg::RecoveryRequestGate::default();
    }
    fn packet(&mut self, p: &[u8]) -> Result<(), String> {
        self.stats.datagrams += 1;
        if let Some(why) = wire::parse_termination(p) {
            return Err(format!("{why:?}"));
        } else if let Some(ack) = wire::parse_ack(p) {
            if self.delivery.acknowledge(ack.sequence) {
                if let Some(on) = ack.enabled {
                    self.status(on);
                }
            }
        } else if let Some(on) = wire::parse_input_status(p) {
            self.status(on);
        } else if let Some(resp) = wire::parse_latency_probe_response(p) {
            if resp.sequence == self.seq {
                self.last_probe_ack = Some(resp.sequence);
                if let Some(est) = wire::estimate_latency(resp, wall_ms()) {
                    self.stats.rtt_ms = Some(est.network_rtt_ms);
                    self.offset_ms = Some(est.host_clock_offset_ms);
                }
                self.unanswered = 0;
            }
        } else if let Some(cfg) = viewer_decoder::parse_codec_config(p) {
            if self
                .decoder
                .as_ref()
                .is_some_and(|d| !d.codecs[usize::from(cfg.codec == VideoCodec::Hevc)])
            {
                return Err(unsupported(cfg.codec));
            }
            self.config_serial += 1;
            let mut cfg = DecoderConfig::from_wire(cfg, self.generation);
            let changed = cfg.requires_decoder_reset(self.config.as_ref());
            if changed || self.await_config {
                self.await_config = false;
                self.reset_decoder = true;
                self.need_key = true;
            }
            if changed {
                self.advance();
                cfg.generation = self.generation;
                self.assembly.set_codec(cfg.codec);
                self.config = Some(cfg.clone());
                self.events
                    .send(ViewerEvent::DecoderConfig(cfg))
                    .map_err(|_| "viewer closed")?;
            }
        } else if matches!(p.first(), Some(&dg::FRAME_MARKER | &dg::PARITY_MARKER)) {
            self.last_media = Instant::now();
            let ready = self.assembly.packet(p, self.stats.rtt_ms);
            self.frames(ready)?;
        }
        Ok(())
    }
    fn frames(&mut self, frames: Vec<dg::ReassembledFrame>) -> Result<(), String> {
        for frame in frames {
            let now = Instant::now();
            let codec = self.config.as_ref().map_or(VideoCodec::H264, |c| c.codec);
            let keyframe = dg::is_keyframe(&frame.au, codec);
            if let Some(prev) = self.last_id {
                let missing = viewer_decoder::frame_id_missing_count(prev, frame.id);
                if missing > 0 {
                    self.stats.frame_gaps = self.stats.frame_gaps.saturating_add(missing.into());
                    self.need_key = true;
                    self.reset_decoder = true;
                    if self.recovery.should_request(now) {
                        self.link.send(dg::COMMAND_IDR);
                    }
                }
            }
            self.last_id = Some(frame.id);
            self.stats.access_units += 1;
            if let Some(prev) = self.last_au {
                let gap = (now - prev).as_secs_f64() * 1000.;
                self.stats.max_gap_ms = self.stats.max_gap_ms.max(gap);
                self.stats.avg_gap_ms = (now - self.first_au.unwrap()).as_secs_f64() * 1000.
                    / (self.stats.access_units - 1) as f64;
            }
            self.last_au = Some(now);
            self.first_au.get_or_insert(now);
            if keyframe {
                self.stats.keyframes += 1;
                if !self.await_config {
                    self.need_key = false;
                    self.recovery.recovered();
                }
            }
            self.wire_ms = self.offset_ms.and_then(|offset| {
                u16::try_from(i128::from(wall_ms()) + offset - i128::from(frame.send_wall_ms)).ok()
            });
            let pts = frame
                .capture_wall_ms
                .unwrap_or(frame.send_wall_ms)
                .saturating_mul(1000)
                .min(i64::MAX as u64) as i64;
            let au = AccessUnit {
                generation: self.generation,
                pts_us: pts,
                keyframe,
                data: frame.au,
            };
            let job = self.decoder.as_ref().filter(|_| !self.need_key).map(|_| {
                (
                    au.clone(),
                    self.config.clone(),
                    self.reset_decoder,
                    self.config_serial,
                )
            });
            if !self.events.access_unit(au) {
                self.stats.au_event_drops = self.stats.au_event_drops.saturating_add(1);
            }
            if let (Some(d), Some(job)) = (&self.decoder, job) {
                match d.tx.try_send(job) {
                    Ok(()) => self.reset_decoder = false,
                    Err(mpsc::TrySendError::Full(_)) => {
                        self.stats.decoder_drops = self.stats.decoder_drops.saturating_add(1);
                        self.need_key = true;
                        self.reset_decoder = true;
                    }
                    Err(_) => {
                        self.decoder_errors()?;
                        return Err("decoder worker closed".into());
                    }
                }
            }
        }
        Ok(())
    }
    fn decoder_errors(&mut self) -> Result<(), String> {
        while let Some(((generation, serial), e)) =
            self.decoder.as_ref().and_then(|d| d.errors.try_recv().ok())
        {
            match e {
                DecodeFailure::Fatal(s) => return Err(s),
                DecodeFailure::Unsupported(codec) => return Err(unsupported(codec)),
                DecodeFailure::AccessUnit(_) => {
                    self.stats.decoder_drops = self.stats.decoder_drops.saturating_add(1);
                    if self.generation != generation {
                        continue;
                    }
                    self.await_config = self.config_serial == serial;
                    self.need_key = true;
                    self.reset_decoder = true;
                }
            }
        }
        Ok(())
    }
    fn tick(&mut self) -> Result<(), String> {
        let now = Instant::now();
        self.decoder_errors()?;
        let us = self.start.elapsed().as_micros() as u64;
        let (sent, frames) = self.assembly.tick(self.stats.rtt_ms, |p| {
            self.link.send(p);
        });
        self.stats.naks_sent += sent;
        self.frames(frames)?;
        if self.need_key && self.recovery.should_request(now) {
            self.link.send(dg::COMMAND_IDR);
        }
        if wire::heartbeat_due(&mut self.heartbeat, us) {
            self.link.send(wire::HEARTBEAT_MAGIC);
        }
        self.flush_input();
        let urgent = self.stats.frame_gaps != self.last_gap_count;
        let interval = Duration::from_millis(if urgent { 100 } else { 1000 });
        if self.last_feedback.is_none_or(|t| now - t >= interval) {
            if self.last_feedback.is_some() && self.last_probe_ack != Some(self.seq) {
                self.unanswered += 1;
            }
            if self.unanswered >= 3 && now - self.last_media >= Duration::from_secs(3) {
                return Err("host unreachable (three unanswered probes without media)".into());
            }
            self.seq = self.seq.wrapping_add(1);
            self.link
                .send(&wire::encode_latency_probe(self.seq, wall_ms()));
            self.stats.incomplete_aus = self.assembly.incomplete();
            let body = wire::encode_receiver_feedback(wire::ReceiverFeedback {
                frame_gaps: self.stats.frame_gaps,
                input_drops: self.stats.decoder_drops,
                incomplete_aus: self.stats.incomplete_aus,
                stale_frames: 0,
                network_rtt_ms: self.stats.rtt_ms.unwrap_or(65535).min(65535) as u16,
                wire_to_decoder_ms: self.wire_ms.unwrap_or(u16::MAX),
                stale_input_drops: 0,
                output_burst_discards: 0,
                rendered_fps: dg::rendered_fps_from_feedback(
                    std::mem::take(&mut self.presented),
                    0,
                    (now - self.last_feedback.unwrap_or(self.start)).as_millis() as u64,
                ),
            });
            self.stats.feedback_sent += u64::from(self.link.send(&body));
            self.last_feedback = Some(now);
            self.last_gap_count = self.stats.frame_gaps;
            let _ = self.events.send(ViewerEvent::Stats(self.stats.clone()));
        }
        Ok(())
    }
    fn flush_input(&mut self) {
        let now = self.start.elapsed().as_micros() as u64;
        match self.delivery.next(now) {
            InputStep::Send(next) => {
                self.link.send(&wire::encode_input(&next));
            }
            InputStep::Exhausted => {
                self.buttons = 0;
                let count = 1 + self.inputs.discard_pending();
                self.stats.reliable_input_drops =
                    self.stats.reliable_input_drops.saturating_add(count);
                let _ = self.events.send(ViewerEvent::InputDropped { count });
            }
            InputStep::Wait => {}
        }
    }
    fn status(&mut self, on: bool) {
        if self.enabled != Some(on) {
            self.enabled = Some(on);
            self.inputs.permission(on);
            if !on {
                self.input(InputEvent::ReleaseAll);
            }
            let _ = self.events.send(ViewerEvent::InputStatus { enabled: on });
        }
    }
    fn input(&mut self, event: InputEvent) {
        use wire::InputEvent as W;
        if self.enabled != Some(true) && !matches!(event, InputEvent::ReleaseAll) {
            return;
        }
        let e = match event {
            InputEvent::PointerMove { x, y, buttons } => {
                self.buttons = buttons;
                W::PointerMove {
                    x,
                    y,
                    buttons,
                    pressure: None,
                }
            }
            InputEvent::PointerButton { x, y, button, down } => {
                if down {
                    self.buttons |= u32::from(button);
                } else {
                    self.buttons &= !u32::from(button);
                }
                W::PointerButton {
                    x,
                    y,
                    button,
                    down,
                    buttons: self.buttons,
                    pressure: None,
                }
            }
            InputEvent::Key {
                key_code,
                meta_state,
                down,
                repeat,
            } => W::Key {
                key_code,
                scan_code: 0,
                meta_state,
                down,
                repeat,
            },
            InputEvent::Scroll { h, v } => W::Scroll {
                horizontal_milli_lines: h,
                vertical_milli_lines: v,
            },
            InputEvent::ReleaseAll => {
                self.buttons = 0;
                W::ReleaseAll
            }
            InputEvent::Text(text) => W::Text { text },
        };
        self.delivery.push(e);
    }
}
fn wall_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
