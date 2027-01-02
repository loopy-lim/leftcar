#![allow(dead_code)]
use leftcar_viewer::media_datagram::{
    classify_frame_gap, nack_grace_duration, parse_fragment, parse_parity, should_feed_frame,
    should_freeze_after_network_loss, CompletedFecGroups, FecGroup, FrameFragment, FrameGapReason,
    FrameReassembler, ReassembledFrame, RecoveryRequestGate, RestoredFragment,
    MAX_ACTIVE_FEC_GROUPS,
};
use media_adaptive::{
    adaptive_config, initial_bitrate, AdaptiveController, AdaptiveDecision, AdaptiveReason,
    WindowObservation, ADAPTIVE_WINDOW,
};
use media_pacing::{DrainIo, MediaPacer};
use media_retransmit::{RetransmitRing, RetransmitServe};
use serde::Serialize;
use std::cell::RefCell;
use std::cmp::{Ordering, Reverse};
use std::collections::{BinaryHeap, HashMap, VecDeque};
use std::rc::Rc;
use std::time::{Duration, Instant};
use viewer_decoder::VideoCodec;

#[path = "../../../apps/host-desktop/src-tauri/src/fec.rs"]
mod fec;
#[path = "../../../apps/host-desktop/src-tauri/src/media_adaptive.rs"]
mod media_adaptive;
#[path = "../../../apps/host-desktop/src-tauri/src/media_pacing.rs"]
mod media_pacing;
#[path = "../../../apps/host-desktop/src-tauri/src/media_retransmit.rs"]
mod media_retransmit;
#[path = "../../../apps/host-desktop/src-tauri/src/wire.rs"]
mod wire;

const AEAD_OVERHEAD: usize = secure_channel::COUNTER_LEN + secure_channel::TAG_LEN;

#[derive(Clone, Debug)]
struct Scenario {
    rate_mbps: f64,
    rtt_ms: u64,
    jitter_ms: u64,
    loss_ppt: f64,
    buffer_ms: u64,
    duration: Duration,
    fps: u32,
    width: u32,
    height: u32,
    codec: VideoCodec,
    gop: u32,
}

#[derive(Clone, Debug, Serialize)]
struct Report {
    rate_mbps: f64,
    rtt_ms: u64,
    jitter_ms: u64,
    loss_ppt: f64,
    buffer_ms: u64,
    duration_s: f64,
    initial_bitrate_mbps: f64,
    final_bitrate_mbps: f64,
    min_bitrate_mbps: f64,
    cuts: u32,
    steady_bitrate_mbps: f64,
    wire_goodput_mbps: f64,
    steady_goodput_mbps: f64,
    rendered_fps: f64,
    steady_rendered_fps: f64,
    steady_freeze_ms: u64,
    zero_fps_seconds: u32,
    steady_zero_fps_seconds: u32,
    max_render_gap_ms: u64,
    frames_sent: u64,
    frames_rendered: u64,
    frames_dropped_link: u64,
    link_drops_queue: u64,
    link_drops_loss: u64,
    frames_gap: u32,
    incomplete_aus: u64,
    nacks_sent: u32,
    nacks_healed: u32,
    nack_misses: u64,
    idr_requests: u32,
    idr_keyframes: u32,
    idr_suppressed: u32,
    fec_restored_fragments: u64,
    packets_sent: u64,
    packets_delivered: u64,
    max_queue_ms: u64,
}

#[derive(Clone, Copy, Debug)]
struct SecondSample {
    rendered: u64,
    freeze_us: u64,
    delivered_bytes: u64,
    bitrate_bps: u32,
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn chance_ppm(&mut self, ppm: u32) -> bool {
        ppm > 0 && self.next() % 1_000_000 < u64::from(ppm)
    }

    fn range(&mut self, upper: u64) -> u64 {
        if upper == 0 {
            0
        } else {
            self.next() % (upper + 1)
        }
    }
}

#[derive(PartialEq, Eq)]
struct Scheduled {
    at: Duration,
    seq: u64,
    queue_delay: Duration,
    packet: Vec<u8>,
}

impl Ord for Scheduled {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.at, self.seq).cmp(&(other.at, other.seq))
    }
}

impl PartialOrd for Scheduled {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

struct Link {
    capacity_bps: f64,
    one_way: Duration,
    jitter_ms: u64,
    loss_ppm: u32,
    buffer: Duration,
    free_at: Duration,
    seq: u64,
    arrivals: BinaryHeap<Reverse<Scheduled>>,
    packets_sent: u64,
    packets_delivered: u64,
    delivered_bytes: u64,
    dropped_queue: u64,
    dropped_loss: u64,
    max_queue_ms: u64,
}

impl Link {
    fn send(&mut self, packet: Vec<u8>, now: Duration, rng: &mut Rng) {
        self.packets_sent += 1;
        if rng.chance_ppm(self.loss_ppm) {
            self.dropped_loss += 1;
            return;
        }
        let serialization =
            Duration::from_secs_f64(packet.len() as f64 * 8.0 / self.capacity_bps.max(1.0));
        let start = self.free_at.max(now);
        let queue_delay = start.saturating_sub(now);
        if queue_delay > self.buffer {
            self.dropped_queue += 1;
            return;
        }
        let queue_ms = queue_delay.as_millis() as u64;
        self.max_queue_ms = self.max_queue_ms.max(queue_ms);
        self.free_at = start + serialization;
        let jitter = if self.jitter_ms > 0 {
            Duration::from_millis(rng.range(self.jitter_ms))
        } else {
            Duration::ZERO
        };
        let at = self.free_at + self.one_way + jitter;
        self.arrivals.push(Reverse(Scheduled {
            at,
            seq: self.seq,
            queue_delay,
            packet,
        }));
        self.seq += 1;
    }
}

enum HostCommandKind {
    Nack { au_id: u16, indexes: Vec<u16> },
    Idr,
}

struct HostCommand {
    at: Duration,
    kind: HostCommandKind,
}

struct Sim {
    params: Scenario,
    now: Duration,
    base: Instant,
    rng: Rng,
    link: Link,
    ring: RetransmitRing,
    controller: AdaptiveController,
    bitrate: u32,
    initial_bitrate_bps: u32,
    min_bitrate_bps: u32,
    cuts: u32,
    pending_retune: Option<AdaptiveDecision>,
    next_feedback_at: Duration,
    next_second_at: Duration,
    window_gaps0: u32,
    window_incomplete0: u64,
    window_nacks0: u32,
    window_delivered0: u64,
    window_max_queue_ms: u64,
    seconds: Vec<SecondSample>,
    last_second_rendered: u64,
    last_second_freeze_us: u64,
    last_second_delivered: u64,
    commands: Vec<HostCommand>,
    reassembler: FrameReassembler,
    fec_groups: HashMap<(u16, u16), FecGroup>,
    fec_order: VecDeque<(u16, u16)>,
    completed_fec: CompletedFecGroups,
    pending: HashMap<u16, (Duration, ReassembledFrame)>,
    last_delivered: Option<u16>,
    last_id: Option<u16>,
    awaiting_keyframe: bool,
    recovery_gate: RecoveryRequestGate,
    attempted_hole: Option<u16>,
    nack_deadline: Option<Duration>,
    hold_until: Option<Duration>,
    force_keyframe: bool,
    last_idr_at: Option<Duration>,
    frame_index: u32,
    next_au_id: u16,
    frames_sent: u64,
    frames_rendered: u64,
    freeze_started: Option<Duration>,
    freeze_us: u64,
    gaps: u32,
    nacks_sent: u32,
    nacks_healed: u32,
    nack_misses: u64,
    idr_requests: u32,
    idr_keyframes: u32,
    idr_suppressed: u32,
    fec_restored: u64,
    first_render_at: Option<Duration>,
    last_render_at: Option<Duration>,
    max_render_gap_ms: u64,
}

impl Sim {
    fn new(params: Scenario) -> Self {
        let codec = match params.codec {
            VideoCodec::H264 => wire::VideoCodec::H264,
            VideoCodec::Hevc => wire::VideoCodec::Hevc,
        };
        let initial = initial_bitrate(params.width, params.height, params.fps, codec);
        let controller = AdaptiveController::new(adaptive_config(initial));
        let one_way = Duration::from_millis(params.rtt_ms / 2);
        let loss_ppm = (params.loss_ppt.clamp(0.0, 100.0) * 10_000.0).round() as u32;
        let link = Link {
            capacity_bps: params.rate_mbps.max(0.01) * 1_000_000.0,
            one_way,
            jitter_ms: params.jitter_ms,
            loss_ppm,
            buffer: Duration::from_millis(params.buffer_ms),
            free_at: Duration::ZERO,
            seq: 0,
            arrivals: BinaryHeap::new(),
            packets_sent: 0,
            packets_delivered: 0,
            delivered_bytes: 0,
            dropped_queue: 0,
            dropped_loss: 0,
            max_queue_ms: 0,
        };
        let base = Instant::now();
        Self {
            params,
            now: Duration::ZERO,
            base,
            rng: Rng(0x9E37_79B9_7F4A_7C15),
            link,
            ring: RetransmitRing::new(),
            controller,
            bitrate: initial,
            initial_bitrate_bps: initial,
            min_bitrate_bps: initial,
            cuts: 0,
            pending_retune: None,
            next_feedback_at: ADAPTIVE_WINDOW,
            next_second_at: Duration::from_secs(1),
            window_gaps0: 0,
            window_incomplete0: 0,
            window_nacks0: 0,
            window_delivered0: 0,
            window_max_queue_ms: 0,
            seconds: Vec::new(),
            last_second_rendered: 0,
            last_second_freeze_us: 0,
            last_second_delivered: 0,
            commands: Vec::new(),
            reassembler: FrameReassembler::default(),
            fec_groups: HashMap::new(),
            fec_order: VecDeque::new(),
            completed_fec: CompletedFecGroups::default(),
            pending: HashMap::new(),
            last_delivered: None,
            last_id: None,
            awaiting_keyframe: false,
            recovery_gate: RecoveryRequestGate::default(),
            attempted_hole: None,
            nack_deadline: None,
            hold_until: None,
            force_keyframe: false,
            last_idr_at: None,
            frame_index: 0,
            next_au_id: 0,
            frames_sent: 0,
            frames_rendered: 0,
            freeze_started: None,
            freeze_us: 0,
            gaps: 0,
            nacks_sent: 0,
            nacks_healed: 0,
            nack_misses: 0,
            idr_requests: 0,
            idr_keyframes: 0,
            idr_suppressed: 0,
            fec_restored: 0,
            first_render_at: None,
            last_render_at: None,
            max_render_gap_ms: 0,
        }
    }

    fn seal(packet: &[u8]) -> Vec<u8> {
        let mut envelope = Vec::with_capacity(packet.len() + AEAD_OVERHEAD);
        envelope.extend_from_slice(&[0u8; AEAD_OVERHEAD]);
        envelope.extend_from_slice(packet);
        envelope
    }

    fn open(envelope: &[u8]) -> Option<&[u8]> {
        (envelope.len() >= AEAD_OVERHEAD).then(|| &envelope[AEAD_OVERHEAD..])
    }

    fn instant(&self, at: Duration) -> Instant {
        self.base + at
    }

    fn rtt_ms(&self) -> u64 {
        self.params.rtt_ms + self.link.free_at.saturating_sub(self.now).as_millis() as u64
    }

    fn advance(&mut self, delta: Duration) {
        let target = self.now + delta;
        while self.now < target {
            let step = (target - self.now).min(Duration::from_millis(1));
            self.now += step;
            self.deliver_due();
            self.process_commands_due();
            self.viewer_tick();
            if self.now >= self.next_feedback_at {
                self.feedback_tick();
            }
            if self.now >= self.next_second_at {
                self.second_tick();
            }
        }
    }

    fn deliver_due(&mut self) {
        loop {
            let Some(Reverse(next)) = self.link.arrivals.peek() else {
                break;
            };
            if next.at > self.now {
                break;
            }
            let Reverse(scheduled) = self.link.arrivals.pop().unwrap();
            self.link.packets_delivered += 1;
            self.link.delivered_bytes += scheduled.packet.len() as u64;
            let queue_ms = scheduled.queue_delay.as_millis() as u64;
            self.window_max_queue_ms = self.window_max_queue_ms.max(queue_ms);
            let Some(plaintext) = Self::open(&scheduled.packet).map(<[u8]>::to_vec) else {
                continue;
            };
            self.ingest_packet(&plaintext);
        }
    }

    fn ingest_packet(&mut self, packet: &[u8]) {
        let mut frames = Vec::new();
        if packet.first() == Some(&b'G') {
            let Some(fragment) = parse_fragment(packet) else {
                return;
            };
            let group_base = (fragment.index / 8) * 8;
            let group_k = (fragment.count - group_base).min(8) as u8;
            let key = (fragment.id, group_base);
            let completed = self.completed_fec.contains(&key);
            if group_k > 1 && !completed && !self.fec_groups.contains_key(&key) {
                while self.fec_groups.len() >= MAX_ACTIVE_FEC_GROUPS {
                    if let Some(oldest) = self.fec_order.pop_front() {
                        if let Some(group) = self.fec_groups.remove(&oldest) {
                            let _ = group.missing_data_fragments();
                        }
                    } else {
                        break;
                    }
                }
                if let Some(group) = FecGroup::new(fragment.id, group_k, group_base, fragment.count)
                {
                    self.fec_groups.insert(key, group);
                    self.fec_order.push_back(key);
                }
            }
            if !completed {
                let restored = self
                    .fec_groups
                    .get_mut(&key)
                    .and_then(|group| group.push_data_and_restore(fragment));
                if let Some(restored) = restored {
                    self.fec_restored += restored.len() as u64;
                    self.push_restored(restored, &mut frames);
                }
            }
            if let Some(frame) = self.reassembler.push(fragment) {
                frames.push(frame);
            }
        } else if packet.first() == Some(&b'P') {
            let Some(parity) = parse_parity(packet) else {
                return;
            };
            let key = (parity.id, parity.base);
            if self.completed_fec.contains(&key) {
                return;
            }
            if !self.fec_groups.contains_key(&key) {
                while self.fec_groups.len() >= MAX_ACTIVE_FEC_GROUPS {
                    if let Some(oldest) = self.fec_order.pop_front() {
                        if let Some(group) = self.fec_groups.remove(&oldest) {
                            let _ = group.missing_data_fragments();
                        }
                    } else {
                        break;
                    }
                }
                if let Some(group) = FecGroup::new(parity.id, parity.k, parity.base, parity.total) {
                    self.fec_groups.insert(key, group);
                    self.fec_order.push_back(key);
                }
            }
            let mut complete = false;
            let restored = self.fec_groups.get_mut(&key).and_then(|group| {
                let restored = group.push_parity_and_restore(parity);
                complete = group.is_complete() || restored.is_some();
                restored
            });
            if let Some(restored) = restored {
                self.fec_restored += restored.len() as u64;
                self.push_restored(restored, &mut frames);
            }
            if complete {
                self.fec_groups.remove(&key);
                self.fec_order.retain(|queued| *queued != key);
                self.completed_fec.remember(key);
            }
        }
        for frame in frames {
            self.handle_completed(frame);
        }
    }

    fn push_restored(
        &mut self,
        restored: Vec<RestoredFragment>,
        frames: &mut Vec<ReassembledFrame>,
    ) {
        for recovered in restored {
            let fragment = FrameFragment {
                index: recovered.index,
                count: recovered.count,
                id: recovered.id,
                capture_wall_ms: recovered.capture_wall_ms,
                encode_wall_ms: recovered.encode_wall_ms,
                send_wall_ms: recovered.send_wall_ms,
                payload: &recovered.payload,
            };
            if let Some(frame) = self.reassembler.push(fragment) {
                frames.push(frame);
            }
        }
    }

    fn handle_completed(&mut self, frame: ReassembledFrame) {
        let now = self.now;
        let keyframe = leftcar_viewer::media_datagram::is_keyframe(&frame.au, VideoCodec::H264);
        if self.attempted_hole == Some(frame.id) {
            if self.nack_deadline.is_some_and(|deadline| now <= deadline) {
                self.nacks_healed += 1;
            }
            self.clear_nack();
        }
        match self.last_delivered {
            None => {
                if keyframe {
                    self.pending.retain(|id, _| {
                        let forward = id.wrapping_sub(frame.id);
                        forward > 0 && forward < 32768
                    });
                    self.last_delivered = Some(frame.id);
                    self.clear_nack();
                    self.deliver_contiguous(frame);
                } else if !self.pending.contains_key(&frame.id) {
                    self.queue_pending(frame, now);
                }
            }
            Some(last) => {
                let distance = frame.id.wrapping_sub(last);
                if distance == 0 || distance > 32768 {
                    return;
                }
                if keyframe && distance > 1 {
                    self.pending.clear();
                    self.clear_nack();
                    self.last_delivered = Some(frame.id);
                    self.deliver_contiguous(frame);
                    return;
                }
                if self.pending.contains_key(&frame.id) {
                    return;
                }
                self.pending.insert(frame.id, (now, frame));
                let mut ready = Vec::new();
                self.drain_contiguous(&mut ready);
                if !ready.is_empty() {
                    for frame in ready {
                        self.deliver_frame(frame);
                    }
                    return;
                }
                if self.attempted_hole != self.blocked_hole() {
                    self.attempted_hole = None;
                    self.nack_deadline = None;
                    self.hold_until = None;
                }
            }
        }
    }

    fn queue_pending(&mut self, frame: ReassembledFrame, now: Duration) {
        while self.pending.len() >= 3 {
            let Some(oldest) = self
                .pending
                .iter()
                .min_by_key(|(_, (received, _))| *received)
                .map(|(id, _)| *id)
            else {
                break;
            };
            self.pending.remove(&oldest);
        }
        self.pending.insert(frame.id, (now, frame));
    }

    fn blocked_hole(&self) -> Option<u16> {
        let last = self.last_delivered?;
        if self.pending.is_empty() {
            return None;
        }
        let expected = last.wrapping_add(1);
        (!self.pending.contains_key(&expected)).then_some(expected)
    }

    fn clear_nack(&mut self) {
        self.attempted_hole = None;
        self.nack_deadline = None;
        self.hold_until = None;
    }

    fn drain_contiguous(&mut self, ready: &mut Vec<ReassembledFrame>) {
        loop {
            let Some(last) = self.last_delivered else {
                return;
            };
            let expected = last.wrapping_add(1);
            let Some((_, frame)) = self.pending.remove(&expected) else {
                return;
            };
            self.last_delivered = Some(frame.id);
            ready.push(frame);
        }
    }

    fn deliver_contiguous(&mut self, frame: ReassembledFrame) {
        let mut ready = vec![frame];
        self.drain_contiguous(&mut ready);
        for frame in ready {
            self.deliver_frame(frame);
        }
    }

    fn deliver_frame(&mut self, frame: ReassembledFrame) {
        let keyframe = leftcar_viewer::media_datagram::is_keyframe(&frame.au, VideoCodec::H264);
        let gap = classify_frame_gap(self.last_id, frame.id, false, self.awaiting_keyframe);
        self.last_id = Some(frame.id);
        if let FrameGapReason::NetworkLoss { missing } = gap {
            self.gaps = self.gaps.saturating_add(1);
            if should_freeze_after_network_loss(missing, keyframe, false) {
                self.awaiting_keyframe = true;
                self.start_freeze();
                self.request_idr();
            }
        }
        if should_feed_frame(gap, keyframe, false) && (!self.awaiting_keyframe || keyframe) {
            self.awaiting_keyframe = false;
            self.recovery_gate.recovered();
            self.render();
        }
    }

    fn render(&mut self) {
        if let Some(started) = self.freeze_started.take() {
            self.freeze_us += self.now.saturating_sub(started).as_micros() as u64;
        }
        if self.first_render_at.is_none() {
            self.first_render_at = Some(self.now);
        }
        if let Some(previous) = self.last_render_at {
            let gap_ms = self.now.saturating_sub(previous).as_millis() as u64;
            self.max_render_gap_ms = self.max_render_gap_ms.max(gap_ms);
        }
        self.last_render_at = Some(self.now);
        self.frames_rendered += 1;
    }

    fn start_freeze(&mut self) {
        if self.freeze_started.is_none() {
            self.freeze_started = Some(self.now);
        }
    }

    fn request_idr(&mut self) {
        if self.recovery_gate.should_request(self.instant(self.now)) {
            self.idr_requests += 1;
            self.commands.push(HostCommand {
                at: self.now + self.link.one_way,
                kind: HostCommandKind::Idr,
            });
        }
    }

    fn process_commands_due(&mut self) {
        let now = self.now;
        let mut due = Vec::new();
        let mut remaining = Vec::new();
        for command in self.commands.drain(..) {
            if command.at <= now {
                due.push(command);
            } else {
                remaining.push(command);
            }
        }
        self.commands = remaining;
        for command in due {
            match command.kind {
                HostCommandKind::Nack { au_id, indexes } => {
                    let served: RetransmitServe =
                        self.ring.serve(au_id, &indexes, self.instant(now));
                    self.nack_misses += served.missed as u64;
                    for packet in served.packets {
                        let envelope = Self::seal(&packet);
                        self.link.send(envelope, now, &mut self.rng);
                    }
                }
                HostCommandKind::Idr => {
                    let cooldown = if self.bitrate <= 6_000_000 {
                        Duration::from_millis(2_500)
                    } else {
                        Duration::from_millis(750)
                    };
                    let ready = self
                        .last_idr_at
                        .is_none_or(|last| now.saturating_sub(last) >= cooldown);
                    if ready && !self.force_keyframe {
                        self.force_keyframe = true;
                        self.last_idr_at = Some(now);
                        self.idr_keyframes += 1;
                    } else {
                        self.idr_suppressed += 1;
                    }
                }
            }
        }
    }

    fn viewer_tick(&mut self) {
        let now = self.now;
        let hole = self.blocked_hole();
        if hole.is_none() {
            if self.attempted_hole.is_some() && self.pending.is_empty() {
                self.clear_nack();
            }
        } else if !self.awaiting_keyframe {
            let hole = hole.unwrap();
            if self.attempted_hole != Some(hole) {
                let indexes = match self.reassembler.missing_fragment_indexes(hole) {
                    Some(missing) if !missing.is_empty() && missing.len() <= 40 => Some(missing),
                    Some(_) => None,
                    None => Some((0..40u16).collect()),
                };
                if let Some(indexes) = indexes {
                    let deadline = now + nack_grace_duration(Some(self.rtt_ms()));
                    self.attempted_hole = Some(hole);
                    self.nack_deadline = Some(deadline);
                    self.hold_until = Some(deadline);
                    self.nacks_sent += indexes.len().div_ceil(20) as u32;
                    for chunk in indexes.chunks(20) {
                        self.commands.push(HostCommand {
                            at: now + self.link.one_way,
                            kind: HostCommandKind::Nack {
                                au_id: hole,
                                indexes: chunk.to_vec(),
                            },
                        });
                    }
                }
            }
        }
        if let Some(deadline) = self.nack_deadline {
            if now >= deadline && self.hold_until == Some(deadline) {
                self.hold_until = None;
            }
        }
        if self.blocked_hole().is_some() {
            let hold_active = self.hold_until.is_some_and(|deadline| now < deadline);
            let flush_threshold = if hold_active { 48 } else { 3 };
            let waited = self
                .pending
                .values()
                .any(|(received, _)| now.saturating_sub(*received) >= Duration::from_millis(8));
            let hold_expired = self.hold_until.is_some_and(|deadline| now >= deadline);
            let should_flush = self.pending.len() >= flush_threshold
                || (waited && !hold_active)
                || (hold_expired && waited);
            if should_flush {
                self.flush_next_available();
            }
        }
    }

    fn flush_next_available(&mut self) {
        let Some(last) = self.last_delivered else {
            return;
        };
        let next = self
            .pending
            .keys()
            .copied()
            .min_by_key(|id| id.wrapping_sub(last));
        let Some(next) = next else {
            return;
        };
        if next == last.wrapping_add(1) {
            let frame = self.pending.remove(&next).unwrap().1;
            self.deliver_contiguous(frame);
            return;
        }
        let Some((_, frame)) = self.pending.remove(&next) else {
            return;
        };
        self.last_delivered = Some(frame.id);
        let mut ready = vec![frame];
        self.drain_contiguous(&mut ready);
        self.clear_nack();
        for frame in ready {
            self.deliver_frame(frame);
        }
    }

    fn feedback_tick(&mut self) {
        let incomplete = self.reassembler.incomplete_evictions();
        let observation = WindowObservation {
            incomplete_aus: incomplete.saturating_sub(self.window_incomplete0) as u32,
            frame_gaps: self.gaps.saturating_sub(self.window_gaps0),
            stale_frames: 0,
            retransmit_requests: self.nacks_sent.saturating_sub(self.window_nacks0),
            send_failures: 0,
            rtt_ms: Some((self.params.rtt_ms + self.window_max_queue_ms) as u32),
        };
        self.window_gaps0 = self.gaps;
        self.window_incomplete0 = incomplete;
        self.window_nacks0 = self.nacks_sent;
        self.window_max_queue_ms = 0;
        let decision = self.controller.observe(observation);
        if matches!(
            decision.reason,
            AdaptiveReason::HardCut | AdaptiveReason::LossCut | AdaptiveReason::DelayCut
        ) {
            self.cuts += 1;
        }
        self.bitrate = decision.bitrate;
        self.min_bitrate_bps = self.min_bitrate_bps.min(self.bitrate);
        self.pending_retune = Some(decision);
        self.next_feedback_at += ADAPTIVE_WINDOW;
    }

    fn second_tick(&mut self) {
        let delivered = self.link.delivered_bytes;
        self.seconds.push(SecondSample {
            rendered: self.frames_rendered - self.last_second_rendered,
            freeze_us: self.freeze_us - self.last_second_freeze_us,
            delivered_bytes: delivered.saturating_sub(self.last_second_delivered),
            bitrate_bps: self.bitrate,
        });
        self.last_second_rendered = self.frames_rendered;
        self.last_second_freeze_us = self.freeze_us;
        self.last_second_delivered = delivered;
        self.next_second_at += Duration::from_secs(1);
    }

    fn make_payload(&mut self) -> Vec<u8> {
        let keyframe = if self.force_keyframe {
            self.force_keyframe = false;
            true
        } else {
            self.frame_index % self.params.gop.max(1) == 0
        };
        let average = (self.bitrate as f64 / 8.0 / f64::from(self.params.fps.max(1))).max(64.0);
        let index = f64::from(self.frame_index);
        let wave = 1.0 + 0.18 * (index * 0.11).sin() + 0.06 * (index * 0.37).sin();
        let size = if keyframe {
            (average * 3.0).round() as usize
        } else {
            (average * wave).round().max(64.0) as usize
        };
        let mut payload = vec![0x55u8; size];
        payload[..5].copy_from_slice(&[0, 0, 0, 1, if keyframe { 0x65 } else { 0x41 }]);
        self.frame_index = self.frame_index.wrapping_add(1);
        payload
    }

    fn prepare_frame(&mut self) -> Option<(Vec<Vec<u8>>, Vec<Vec<u8>>)> {
        let payload = self.make_payload();
        let au_id = self.next_au_id;
        self.next_au_id = self.next_au_id.wrapping_add(1);
        let wall_ms = self.now.as_millis() as u64;
        let data =
            wire::media_datagrams_with_limit(au_id, wall_ms, &payload, wire::REMOTE_DATAGRAM);
        if data.is_empty() {
            return None;
        }
        let parity = fec::parity_datagrams_for_media_with_parity(
            au_id,
            wall_ms,
            &data,
            self.controller.decision().fec_parity,
        );
        let mut packets = Vec::with_capacity(data.len() + parity.len());
        packets.extend(data.iter().cloned());
        packets.extend(parity);
        Some((packets, data))
    }

    fn finish_frame(&mut self, data: &[Vec<u8>]) {
        let now_instant = self.instant(self.now);
        for datagram in data {
            self.ring.store(datagram, now_instant);
        }
        self.frames_sent += 1;
    }
}

struct LabIo {
    world: Rc<RefCell<Sim>>,
}

impl DrainIo for LabIo {
    fn now(&self) -> Duration {
        self.world.borrow().now
    }

    fn wait(&mut self, duration: Duration) {
        self.world.borrow_mut().advance(duration);
    }

    fn cancelled(&self) -> bool {
        false
    }

    fn prepare(&mut self, packet: &[u8]) -> std::io::Result<Vec<u8>> {
        Ok(Sim::seal(packet))
    }

    fn submit(&mut self, packet: &[u8]) -> std::io::Result<usize> {
        let mut world = self.world.borrow_mut();
        let sim = &mut *world;
        sim.link.send(packet.to_vec(), sim.now, &mut sim.rng);
        Ok(packet.len())
    }
}

fn parse_args() -> Result<(Vec<Scenario>, bool), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        println!(
            "usage: leftcar-network-lab [--rates 1,2,5,10,20,50] [--rate-mbps N] \
             [--rtt-ms 40] [--jitter-ms 0] [--loss-ppt 0] [--buffer-ms 120] \
             [--duration 20] [--fps 60] [--width 1920] [--height 1080] \
             [--codec h264|hevc] [--gop 120] [--json]"
        );
        std::process::exit(0);
    }
    let value = |flag: &str| -> Option<String> {
        args.iter()
            .position(|arg| arg == flag)
            .and_then(|index| args.get(index + 1))
            .cloned()
    };
    let number = |flag: &str, default: f64| -> Result<f64, String> {
        value(flag)
            .map(|raw| {
                raw.parse::<f64>()
                    .map_err(|_| format!("{flag} must be a number"))
            })
            .transpose()
            .map(|parsed| parsed.unwrap_or(default))
    };
    let integer = |flag: &str, default: u64| -> Result<u64, String> {
        value(flag)
            .map(|raw| {
                raw.parse::<u64>()
                    .map_err(|_| format!("{flag} must be an integer"))
            })
            .transpose()
            .map(|parsed| parsed.unwrap_or(default))
    };
    let rates = if let Some(raw) = value("--rate-mbps") {
        raw.split(',')
            .map(|part| {
                part.parse::<f64>()
                    .map_err(|_| "--rate-mbps must be numeric".to_string())
            })
            .collect::<Result<Vec<_>, _>>()?
    } else if let Some(raw) = value("--rates") {
        raw.split(',')
            .map(|part| {
                part.parse::<f64>()
                    .map_err(|_| "--rates must be numeric".to_string())
            })
            .collect::<Result<Vec<_>, _>>()?
    } else {
        vec![3.0, 5.0, 8.0, 12.0, 20.0, 50.0]
    };
    if rates.is_empty() || rates.iter().any(|rate| !rate.is_finite() || *rate <= 0.0) {
        return Err("rates must be positive Mbps values".into());
    }
    let duration_s = number("--duration", 20.0)?;
    let rtt_ms = integer("--rtt-ms", 40)?;
    let jitter_ms = integer("--jitter-ms", 0)?;
    let loss_ppt = number("--loss-ppt", 0.0)?;
    let buffer_ms = integer("--buffer-ms", 120)?;
    let fps = integer("--fps", 60)?;
    let width = integer("--width", 1920)?;
    let height = integer("--height", 1080)?;
    let gop = integer("--gop", 120)?;
    let codec = match value("--codec").as_deref().unwrap_or("h264") {
        "h264" | "H264" => VideoCodec::H264,
        "hevc" | "HEVC" => VideoCodec::Hevc,
        other => return Err(format!("unsupported codec: {other}")),
    };
    if !(duration_s > 0.0 && duration_s <= 600.0) || fps == 0 || width < 2 || height < 2 || gop == 0
    {
        return Err("invalid duration, fps, dimensions or gop".into());
    }
    let scenarios: Vec<Scenario> = rates
        .into_iter()
        .map(|rate_mbps| Scenario {
            rate_mbps,
            rtt_ms,
            jitter_ms,
            loss_ppt,
            buffer_ms,
            duration: Duration::from_secs_f64(duration_s),
            fps: fps as u32,
            width: width as u32,
            height: height as u32,
            codec,
            gop: gop as u32,
        })
        .collect();
    Ok((scenarios, args.iter().any(|arg| arg == "--json")))
}

fn run_scenario(params: Scenario) -> Report {
    let initial_params = params.clone();
    let world = Rc::new(RefCell::new(Sim::new(params.clone())));
    let initial_bps = world.borrow().initial_bitrate_bps;
    let mut pacer = MediaPacer::with_plaintext_limit(
        initial_bps,
        params.fps,
        false,
        Duration::ZERO,
        wire::REMOTE_DATAGRAM,
    );
    let frame_interval = Duration::from_secs_f64(1.0 / f64::from(params.fps.max(1)));
    let mut next_frame_at = Duration::ZERO;
    while world.borrow().now < params.duration {
        let now = world.borrow().now;
        if now >= next_frame_at {
            let prepared = world.borrow_mut().prepare_frame();
            let Some((packets, data)) = prepared else {
                break;
            };
            let mut io = LabIo {
                world: world.clone(),
            };
            let result = pacer.drain(&packets, true, &mut io);
            if result.is_err() {
                break;
            }
            let mut sim = world.borrow_mut();
            sim.finish_frame(&data);
            if let Some(decision) = sim.pending_retune.take() {
                pacer.retune(decision.bitrate, params.fps, decision.fec_parity);
            }
            while next_frame_at <= sim.now {
                next_frame_at += frame_interval;
            }
        } else {
            let step = (next_frame_at - now).min(Duration::from_millis(1));
            world.borrow_mut().advance(step);
            if let Some(decision) = world.borrow_mut().pending_retune.take() {
                pacer.retune(decision.bitrate, params.fps, decision.fec_parity);
            }
        }
    }
    let sim = world.borrow();
    let total_s = sim.now.as_secs_f64().max(0.001);
    let steady_seconds = ((params.duration.as_secs_f64() * 0.25).round() as usize).clamp(1, 10);
    let tail = if sim.seconds.len() > steady_seconds {
        &sim.seconds[sim.seconds.len() - steady_seconds..]
    } else {
        &sim.seconds[..]
    };
    let tail_len = tail.len().max(1) as f64;
    let steady_rendered = tail.iter().map(|sample| sample.rendered).sum::<u64>() as f64 / tail_len;
    let steady_freeze_ms = tail.iter().map(|sample| sample.freeze_us).sum::<u64>() / 1000;
    let zero_fps_seconds = sim
        .seconds
        .iter()
        .filter(|sample| sample.rendered == 0)
        .count() as u32;
    let steady_zero_fps_seconds = tail.iter().filter(|sample| sample.rendered == 0).count() as u32;
    let mut max_render_gap_ms = sim.max_render_gap_ms;
    if let Some(first) = sim.first_render_at {
        max_render_gap_ms = max_render_gap_ms.max(first.as_millis() as u64);
    }
    if let Some(last) = sim.last_render_at {
        max_render_gap_ms = max_render_gap_ms.max(sim.now.saturating_sub(last).as_millis() as u64);
    } else {
        max_render_gap_ms = max_render_gap_ms.max(sim.now.as_millis() as u64);
    }
    let steady_bitrate = tail
        .iter()
        .map(|sample| f64::from(sample.bitrate_bps))
        .sum::<f64>()
        / tail_len
        / 1_000_000.0;
    let steady_goodput = if tail.is_empty() {
        0.0
    } else {
        let bytes = tail
            .iter()
            .map(|sample| sample.delivered_bytes)
            .sum::<u64>();
        bytes as f64 * 8.0 / 1_000_000.0 / tail_len
    };
    let delivered_bytes = sim.link.delivered_bytes;
    Report {
        rate_mbps: initial_params.rate_mbps,
        rtt_ms: initial_params.rtt_ms,
        jitter_ms: initial_params.jitter_ms,
        loss_ppt: initial_params.loss_ppt,
        buffer_ms: initial_params.buffer_ms,
        duration_s: total_s,
        initial_bitrate_mbps: f64::from(sim.initial_bitrate_bps) / 1_000_000.0,
        final_bitrate_mbps: f64::from(sim.bitrate) / 1_000_000.0,
        min_bitrate_mbps: f64::from(sim.min_bitrate_bps) / 1_000_000.0,
        cuts: sim.cuts,
        steady_bitrate_mbps: steady_bitrate,
        wire_goodput_mbps: delivered_bytes as f64 * 8.0 / 1_000_000.0 / total_s,
        steady_goodput_mbps: steady_goodput,
        rendered_fps: sim.frames_rendered as f64 / total_s,
        steady_rendered_fps: steady_rendered,
        steady_freeze_ms,
        zero_fps_seconds,
        steady_zero_fps_seconds,
        max_render_gap_ms,
        frames_sent: sim.frames_sent,
        frames_rendered: sim.frames_rendered,
        frames_dropped_link: sim.link.dropped_queue + sim.link.dropped_loss,
        link_drops_queue: sim.link.dropped_queue,
        link_drops_loss: sim.link.dropped_loss,
        frames_gap: sim.gaps,
        incomplete_aus: sim.reassembler.incomplete_evictions(),
        nacks_sent: sim.nacks_sent,
        nacks_healed: sim.nacks_healed,
        nack_misses: sim.nack_misses,
        idr_requests: sim.idr_requests,
        idr_keyframes: sim.idr_keyframes,
        idr_suppressed: sim.idr_suppressed,
        fec_restored_fragments: sim.fec_restored,
        packets_sent: sim.link.packets_sent,
        packets_delivered: sim.link.packets_delivered,
        max_queue_ms: sim.link.max_queue_ms,
    }
}

fn main() {
    let (scenarios, json) = match parse_args() {
        Ok(parsed) => parsed,
        Err(message) => {
            eprintln!("leftcar-network-lab: {message}");
            std::process::exit(2);
        }
    };
    let reports: Vec<Report> = scenarios.into_iter().map(run_scenario).collect();
    if json {
        println!("{}", serde_json::to_string_pretty(&reports).unwrap());
        return;
    }
    println!(
        "{:>7} {:>6} {:>7} {:>9} {:>9} {:>9} {:>9} {:>8} {:>8} {:>7} {:>6} {:>7} {:>7} {:>7} {:>6} {:>6}",
        "link", "rtt", "loss%", "initMb", "finalMb", "steadyMb", "goodput", "fps", "steady", "freeze", "zero", "gapMs", "gaps", "nack", "heal", "idr"
    );
    for report in reports {
        println!(
            "{:>7.1} {:>6} {:>7.2} {:>9.2} {:>9.2} {:>9.2} {:>9.2} {:>8.1} {:>8.1} {:>7} {:>6} {:>7} {:>7} {:>7} {:>6} {:>6}",
            report.rate_mbps,
            report.rtt_ms,
            report.loss_ppt,
            report.initial_bitrate_mbps,
            report.final_bitrate_mbps,
            report.steady_bitrate_mbps,
            report.steady_goodput_mbps,
            report.rendered_fps,
            report.steady_rendered_fps,
            report.steady_freeze_ms,
            report.steady_zero_fps_seconds,
            report.max_render_gap_ms,
            report.frames_gap,
            report.nacks_sent,
            report.nacks_healed,
            report.idr_keyframes,
        );
    }
}
