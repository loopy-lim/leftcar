//! Bounded ordinary media submissions, shared by captured output and the idle pump.
//!
//! This is a local submission policy, not delivery or OS/NIC batching evidence.
use std::io;
use std::time::Duration;

const MAX_BURST_PACKETS: u64 = 8;
const MAX_BURST_BYTES: usize =
    8 * (crate::wire::MAX_DATAGRAM + secure_channel::COUNTER_LEN + secure_channel::TAG_LEN + 4);
const WAIT_SLICE: Duration = Duration::from_millis(1);
const DRAIN_DEADLINE: Duration = Duration::from_secs(1);
/// 큰 AU(4K IDR 등)가 예산 안에서도 기본 마감 안에 못 끝날 때 마감을 늘리는
/// 상한. 예산 기반 산정이므로 소켓이 실제로 막힌 경우(확장 마감+기본 여유
/// 초과)는 여전히 Deadline로 종료된다.
const MAX_DEADLINE_EXTENSION: Duration = Duration::from_secs(4);

/// 배출 예산의 여유 배율. 인코더 비트레이트에서 유도한 예산은 정상 상태를
/// 정확히 커버할 뿐 60fps 프레임 예산(16.7ms) 안에 여유가 0이라, IDR 버스트나
/// CBR 오버슈트가 오면 캡처 스레드 안의 drain이 잠들어 프레임 레이트가
/// 부드럽게 60→~40fps로 내려앉았다. 2배면 평균 AU가 프레임 예산의 절반에
/// 배출된다. 버스트 상한(MAX_BURST_*)은 그대로고 지속 와이어 레이트는
/// 인코더가 결정하므로, 링크는 같은 마이크로버스트와 같은 평균을 본다 —
/// 프레임 레이트를 깎는 페이싱 자체가 사라진다.
const PACING_HEADROOM: u64 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub enum DrainError {
    Cancelled,
    Deadline,
    Submission,
    PacketTooLarge,
    Terminal,
}

/// Cumulative for one capture worker. Bytes mean successful local submissions;
/// unknown partial TCP writes are reported separately, never guessed as zero.
#[derive(Debug, serde::Serialize)]
pub struct TerminalCause {
    stage: &'static str,
    kind: String,
    raw_os_error: Option<i32>,
}
#[derive(Default, Debug, serde::Serialize)]
pub struct DrainMetrics {
    pub terminal_cause: Option<TerminalCause>,
    pub submission_attempts: u64,
    pub submitted_packets: u64,
    pub submitted_wire_bytes: u64,
    pub submission_failures: u64,
    pub preparation_failures: u64,
    pub short_submissions: u64,
    pub unknown_partial_tcp_failures: u64,
    pub completed_aus: u64,
    pub cancelled_drains: u64,
    pub deadline_drains: u64,
    /// 예산 산정으로 AU 마감을 늘린 드레인 수 — 정상 예산보다 큰 IDR 등.
    pub deadline_extensions: u64,
    pub paced_delay_us: u64,
    pub max_au_drain_us: u64,
    pub bursts: u64,
    pub max_burst_packets: u64,
    pub max_burst_wire_bytes: u64,
    pub isolated_config_packets: u64,
    pub max_isolated_config_wire_bytes: u64,
}

/// The real adapter seals one packet and submits its exact envelope. Tests
/// replace only time and socket effects, not the pacing/drain policy.
pub trait DrainIo {
    fn now(&self) -> Duration;
    fn wait(&mut self, duration: Duration);
    fn cancelled(&self) -> bool;
    fn prepare(&mut self, packet: &[u8]) -> io::Result<Vec<u8>>;
    fn submit(&mut self, packet: &[u8]) -> io::Result<usize>;
}

pub struct MediaPacer {
    metrics: DrainMetrics,
    bytes_per_second: f64,
    credit: f64,
    updated: Duration,
    burst_packets: u64,
    burst_bytes: usize,
    tcp: bool,
    plaintext_limit: usize,
    terminal: Option<DrainError>,
}

/// Wire bytes per second the pacer may submit for one second of encoded
/// output: the payload plus LT/AEAD/TCP framing, FEC parity at the current
/// level (`parity_per_group` rows per full eight-fragment group plus one tail
/// parity per AU) and one configuration packet per AU, times the headroom.
pub fn transport_bytes_per_second(
    bitrate: u32,
    fps: u32,
    tcp: bool,
    plaintext_limit: usize,
    parity_per_group: usize,
) -> u64 {
    let plaintext_limit =
        plaintext_limit.clamp(crate::wire::REMOTE_DATAGRAM, crate::wire::MAX_DATAGRAM);
    let payload_limit = plaintext_limit - crate::wire::FRAME_HEADER_V2_LEN;
    let overhead = secure_channel::COUNTER_LEN + secure_channel::TAG_LEN + if tcp { 4 } else { 0 };
    let payload_rate = u64::from(bitrate.max(1)).div_ceil(8);
    let frames = u64::from(fps.max(1));
    let fragments = payload_rate.div_ceil(payload_limit as u64) + frames;
    let parity_count = fragments.div_ceil(8)
        * parity_per_group.max(crate::fec::DEFAULT_FULL_GROUP_PARITY) as u64
        + frames;
    let parity_wire = payload_limit + 2 + crate::wire::PARITY_HEADER + overhead;
    PACING_HEADROOM
        * (payload_rate
            + fragments * (crate::wire::FRAME_HEADER_V1_LEN + overhead) as u64
            + parity_count * parity_wire as u64
            + frames * (plaintext_limit + overhead) as u64)
}

impl MediaPacer {
    pub fn new(bitrate: u32, fps: u32, tcp: bool, now: Duration) -> Self {
        Self::with_plaintext_limit(bitrate, fps, tcp, now, crate::wire::MAX_DATAGRAM)
    }

    pub fn with_plaintext_limit(
        bitrate: u32,
        fps: u32,
        tcp: bool,
        now: Duration,
        plaintext_limit: usize,
    ) -> Self {
        let plaintext_limit =
            plaintext_limit.clamp(crate::wire::REMOTE_DATAGRAM, crate::wire::MAX_DATAGRAM);
        // Encoded budget plus actual LT/AEAD/TCP framing, existing full8 FEC
        // parity (2/8), one rounded fragment and one tail parity per AU.
        // Reserve a full ordinary CFG per AU too. This bounds steady configured
        // payload without permanent debt from parity/encryption overhead.
        let bytes_per_second = transport_bytes_per_second(
            bitrate,
            fps,
            tcp,
            plaintext_limit,
            crate::fec::DEFAULT_FULL_GROUP_PARITY,
        );
        Self {
            metrics: DrainMetrics::default(),
            bytes_per_second: bytes_per_second as f64,
            credit: MAX_BURST_BYTES as f64,
            updated: now,
            burst_packets: 0,
            burst_bytes: 0,
            tcp,
            plaintext_limit: plaintext_limit
                .clamp(crate::wire::REMOTE_DATAGRAM, crate::wire::MAX_DATAGRAM),
            terminal: None,
        }
    }

    /// Follow an adaptive decision: the new CBR target and FEC level set the
    /// transport budget. Accumulated credit stays, so a cut never causes a
    /// catch-up burst and a raise cannot outpace the new rate.
    pub fn retune(&mut self, bitrate: u32, fps: u32, parity_per_group: usize) {
        self.bytes_per_second = transport_bytes_per_second(
            bitrate,
            fps,
            self.tcp,
            self.plaintext_limit,
            parity_per_group,
        ) as f64;
        self.credit = self.credit.min(MAX_BURST_BYTES as f64);
    }

    pub fn plaintext_limit(&self) -> usize {
        self.plaintext_limit
    }

    pub fn metrics(&self) -> &DrainMetrics {
        &self.metrics
    }
    pub fn transport_bytes_per_second(&self) -> u64 {
        self.bytes_per_second as u64
    }
    pub fn terminal(&self) -> Option<DrainError> {
        self.terminal
    }

    fn refill(&mut self, now: Duration) {
        self.credit = (self.credit
            + now.saturating_sub(self.updated).as_secs_f64() * self.bytes_per_second)
            .min(MAX_BURST_BYTES as f64);
        self.updated = now;
    }

    fn boundary(io: &impl DrainIo, deadline: Duration) -> Result<(), DrainError> {
        if io.cancelled() {
            Err(DrainError::Cancelled)
        } else if io.now() >= deadline {
            Err(DrainError::Deadline)
        } else {
            Ok(())
        }
    }

    fn pause(
        &mut self,
        io: &mut impl DrainIo,
        wait: Duration,
        deadline: Duration,
    ) -> Result<(), DrainError> {
        Self::boundary(io, deadline)?;
        let started = io.now();
        io.wait(wait.min(WAIT_SLICE).min(deadline.saturating_sub(started)));
        let ended = io.now();
        self.metrics.paced_delay_us += ended.saturating_sub(started).as_micros() as u64;
        self.refill(ended);
        self.burst_packets = 0;
        self.burst_bytes = 0;
        Self::boundary(io, deadline)
    }

    /// Any incomplete drain poisons the worker's reference chain. Subsequent
    /// output (including another output in the same encoder vector) cannot send.
    pub fn drain(
        &mut self,
        packets: &[Vec<u8>],
        access_unit: bool,
        io: &mut impl DrainIo,
    ) -> Result<(), DrainError> {
        if self.terminal.is_some() {
            return Err(DrainError::Terminal);
        }
        let started = io.now();
        // 정상 예산보다 큰 AU라도 "죽이는" 게 아니라 예산이 말하는 시간만큼
        // 마감을 늘려 완전히 배출한다(2026-09-14). 마감 사망은 재연결 → 재 IDR
        // → 또 사망의 고리를 만들었고, 완전한 배출이 버스트 손실보다 낫다.
        // 확장은 예산 산정 기반 + 상한이므로 막힌 소켓은 그대로 Deadline.
        let overhead =
            secure_channel::COUNTER_LEN + secure_channel::TAG_LEN + if self.tcp { 4 } else { 0 };
        let wire_total: u64 = packets
            .iter()
            .map(|packet| (packet.len() + overhead) as u64)
            .sum();
        let pacing_estimate =
            Duration::from_secs_f64(wire_total as f64 / self.bytes_per_second.max(1.0));
        let extension = pacing_estimate
            .saturating_sub(DRAIN_DEADLINE)
            .min(MAX_DEADLINE_EXTENSION);
        if !extension.is_zero() {
            self.metrics.deadline_extensions += 1;
        }
        let deadline = started + DRAIN_DEADLINE + extension;
        let result = self.drain_inner(packets, io, deadline);
        if access_unit {
            self.metrics.max_au_drain_us = self
                .metrics
                .max_au_drain_us
                .max(io.now().saturating_sub(started).as_micros() as u64);
        }
        match result {
            Ok(()) => self.metrics.completed_aus += u64::from(access_unit),
            Err(error) => {
                self.terminal = Some(error);
                self.metrics.cancelled_drains += u64::from(error == DrainError::Cancelled);
                self.metrics.deadline_drains += u64::from(error == DrainError::Deadline);
            }
        }
        result
    }

    fn drain_inner(
        &mut self,
        packets: &[Vec<u8>],
        io: &mut impl DrainIo,
        deadline: Duration,
    ) -> Result<(), DrainError> {
        for packet in packets {
            Self::boundary(io, deadline)?;
            let envelope = io.prepare(packet).map_err(|error| {
                self.metrics.terminal_cause = Some(TerminalCause {
                    stage: "preparation",
                    kind: format!("{:?}", error.kind()),
                    raw_os_error: error.raw_os_error(),
                });
                self.metrics.preparation_failures += 1;
                DrainError::Submission
            })?;
            let size = envelope.len();
            let isolated_config = size > MAX_BURST_BYTES && packet.starts_with(b"CFG");
            let maximum = secure_channel::MAX_DATAGRAM
                + secure_channel::COUNTER_LEN
                + secure_channel::TAG_LEN
                + if self.tcp { 4 } else { 0 };
            if (size > MAX_BURST_BYTES && !isolated_config) || size > maximum {
                self.metrics.preparation_failures += 1;
                return Err(DrainError::PacketTooLarge);
            }
            Self::boundary(io, deadline)?;
            self.refill(io.now());
            if self.burst_packets > 0
                && (isolated_config
                    || self.burst_packets >= MAX_BURST_PACKETS
                    || self.burst_bytes + size > MAX_BURST_BYTES)
            {
                self.pause(io, WAIT_SLICE, deadline)?;
            }
            // Reserve the whole sealed packet. A large CFG can temporarily make
            // credit negative, but must repay it before its isolated submission.
            // No AU reset and no enlarged idle bucket: following media starts
            // with only the actual remainder after the full charge.
            self.credit -= size as f64;
            while self.credit < 0.0 {
                let wait =
                    Duration::from_secs_f64((-self.credit / self.bytes_per_second).max(1e-9));
                self.pause(io, wait, deadline)?;
            }
            Self::boundary(io, deadline)?;
            self.metrics.submission_attempts += 1;
            let submitted = match io.submit(&envelope) {
                Ok(bytes) => bytes,
                Err(error) => {
                    self.metrics.terminal_cause = Some(TerminalCause {
                        stage: "submission",
                        kind: format!("{:?}", error.kind()),
                        raw_os_error: error.raw_os_error(),
                    });
                    self.metrics.submission_failures += 1;
                    self.metrics.unknown_partial_tcp_failures += u64::from(self.tcp);
                    return Err(DrainError::Submission);
                }
            };
            self.metrics.submitted_wire_bytes += submitted.min(size) as u64;
            if submitted != size {
                self.metrics.terminal_cause = Some(TerminalCause {
                    stage: "submission",
                    kind: "ShortWrite".into(),
                    raw_os_error: None,
                });
                self.metrics.short_submissions += 1;
                self.metrics.submission_failures += 1;
                return Err(DrainError::Submission);
            }
            self.metrics.submitted_packets += 1;
            if isolated_config {
                self.metrics.isolated_config_packets += 1;
                self.metrics.max_isolated_config_wire_bytes =
                    self.metrics.max_isolated_config_wire_bytes.max(size as u64);
                // Force a separate following burst, still using charged credit.
                self.burst_packets = MAX_BURST_PACKETS;
                self.burst_bytes = size;
            } else {
                if self.burst_packets == 0 {
                    self.metrics.bursts += 1;
                }
                self.burst_packets += 1;
                self.burst_bytes += size;
                self.metrics.max_burst_packets =
                    self.metrics.max_burst_packets.max(self.burst_packets);
                self.metrics.max_burst_wire_bytes = self
                    .metrics
                    .max_burst_wire_bytes
                    .max(self.burst_bytes as u64);
            }
            // A synchronous socket call/lock cannot be interrupted here. Even
            // when its final packet succeeds, an expired AU is not complete.
            Self::boundary(io, deadline)?;
        }
        Self::boundary(io, deadline)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retune_follows_bitrate_and_parity_without_a_credit_jump() {
        let start = Duration::from_secs(10);
        let mut pacer = MediaPacer::with_plaintext_limit(10_000_000, 60, false, start, 1_400);
        let base = pacer.transport_bytes_per_second();
        pacer.credit = 1_000.0;
        pacer.retune(5_000_000, 60, 2);
        assert!(pacer.transport_bytes_per_second() < base);
        assert_eq!(pacer.credit, 1_000.0, "a cut must not mint credit");
        pacer.retune(20_000_000, 60, 4);
        assert!(pacer.transport_bytes_per_second() > base * 2);
        // Parity rows add wire budget on top of the same payload.
        let two = transport_bytes_per_second(10_000_000, 60, false, 1_400, 2);
        let four = transport_bytes_per_second(10_000_000, 60, false, 1_400, 4);
        assert!(four > two);
        assert_eq!(
            transport_bytes_per_second(10_000_000, 60, false, 1_400, 0),
            two,
            "a zero parity level means the default"
        );
        // The remote (1200 B) budget simply prices smaller parity datagrams.
        let remote = transport_bytes_per_second(10_000_000, 60, false, 1_200, 2);
        assert!(remote > two * 95 / 100 && remote < two);
    }
    use crate::{fec, wire};
    struct FakeIo {
        now: Duration,
        tcp: bool,
        tx: secure_channel::DatagramSealer,
        sent: Vec<(Duration, usize)>,
        waits: Vec<Duration>,
        cancel_at: Option<usize>,
        cancel_on_wait: bool,
        failure: Option<io::ErrorKind>,
        short: bool,
        send_time: Duration,
    }
    impl FakeIo {
        fn new(tcp: bool) -> Self {
            Self {
                now: Duration::ZERO,
                tcp,
                tx: secure_channel::DatagramSealer::new([7; 32]),
                sent: vec![],
                waits: vec![],
                cancel_at: None,
                cancel_on_wait: false,
                failure: None,
                short: false,
                send_time: Duration::ZERO,
            }
        }
    }
    impl DrainIo for FakeIo {
        fn now(&self) -> Duration {
            self.now
        }
        fn wait(&mut self, duration: Duration) {
            self.now += duration;
            self.waits.push(duration);
        }
        fn cancelled(&self) -> bool {
            self.cancel_at.is_some_and(|count| self.sent.len() >= count)
                || (self.cancel_on_wait && !self.waits.is_empty())
        }
        fn prepare(&mut self, packet: &[u8]) -> io::Result<Vec<u8>> {
            wire::seal_media_packet(&self.tx, packet, self.tcp)
        }
        fn submit(&mut self, packet: &[u8]) -> io::Result<usize> {
            self.now += self.send_time;
            if let Some(kind) = self.failure {
                return Err(io::Error::from(kind));
            }
            self.sent.push((self.now, packet.len()));
            Ok(if self.short {
                packet.len() - 1
            } else {
                packet.len()
            })
        }
    }
    fn au(size: usize) -> Vec<Vec<u8>> {
        let mut packets = wire::media_datagrams(1, 0, &vec![0; size]);
        packets.extend(fec::parity_datagrams_for_media(1, 0, &packets));
        packets
    }
    #[test]
    fn large_config_is_isolated_fully_charged_and_does_not_reset_media_credit() {
        for tcp in [false, true] {
            let mut io = FakeIo::new(tcp);
            let mut pacer = MediaPacer::new(4_000_000, 60, tcp, io.now);
            let mut config = vec![0; 65_536];
            config[..3].copy_from_slice(b"CFG");
            pacer.drain(&[config], false, &mut io).unwrap();
            let cost = 65_536 + 24 + if tcp { 4 } else { 0 };
            // Independent wire budget: payload500000; ceil(payload/1367)+60=426
            // fragments; ceil(426/8)*2+60=168 parity; plus60CFGs; ×2 headroom.
            let overhead = 24 + if tcp { 4 } else { 0 };
            let rate = PACING_HEADROOM
                * (500_000
                    + 426 * (17 + overhead)
                    + 168 * (1367 + 2 + 19 + overhead)
                    + 60 * (1400 + overhead));
            let expected = (cost as f64 - 11_424.0) / rate as f64;
            assert!((io.now.as_secs_f64() - expected).abs() < 0.000001);
            assert!(
                (pacer.credit - (11_424.0 + io.now.as_secs_f64() * rate as f64 - cost as f64))
                    .abs()
                    < 0.01
            );
            let after_config = io.now;
            pacer.drain(&au(1367 * 8), true, &mut io).unwrap();
            let first_media_cost = 1367 + 17 + overhead;
            let next_delay = (first_media_cost as f64 / rate as f64).max(0.001);
            assert!(
                (io.sent[1].0.saturating_sub(after_config).as_secs_f64() - next_delay).abs()
                    < 0.000002
            );
        }
    }

    #[test]
    fn oversized_config_wait_honors_cancellation() {
        let mut io = FakeIo::new(true);
        io.cancel_on_wait = true;
        let mut pacer = MediaPacer::new(4_000_000, 60, true, io.now);
        let mut config = vec![0; 20_000];
        config[..3].copy_from_slice(b"CFG");
        assert_eq!(
            pacer.drain(&[config], false, &mut io),
            Err(DrainError::Cancelled)
        );
        assert!(io.sent.is_empty());
    }
    #[test]
    fn config_above_sealer_limit_fails_before_submission() {
        // 상한 초과 CFG는 제출 전에 Submission으로 거부된다.
        let mut io = FakeIo::new(true);
        let mut pacer = MediaPacer::new(4_000_000, 1, true, io.now);
        let mut config = vec![0; 65_537];
        config[..3].copy_from_slice(b"CFG");
        assert_eq!(
            pacer.drain(&[config], false, &mut io),
            Err(DrainError::Submission)
        );
        assert!(io.sent.is_empty());
        assert_eq!(pacer.metrics().completed_aus, 0);
    }

    #[test]
    fn at_limit_config_with_absurd_budget_drains_within_the_capped_deadline() {
        // bitrate=1bps 예산으로도 64KiB 상한 CFG는 2배 여유 예산이면 마감 확장
        // 상한(1s+4s) 안에 상환되어 완전히 배출된다 — 매달리지 않는 유계 드레인.
        let mut io = FakeIo::new(true);
        let mut pacer = MediaPacer::new(1, 1, true, io.now);
        let mut config = vec![0; 65_536];
        config[..3].copy_from_slice(b"CFG");
        pacer.drain(&[config], false, &mut io).unwrap();
        assert_eq!(io.sent.len(), 1);
        assert_eq!(pacer.metrics().completed_aus, 0);
        assert!(io.now > Duration::from_secs(4));
        assert!(io.now <= Duration::from_secs(5));
    }

    #[test]
    fn oversized_au_with_absurd_budget_terminates_at_the_deadline() {
        // 단일 CFG와 달리 AU는 여러 패킷이 버스트 상한을 반복히 넘기므로
        // bitrate=1bps 예산으로는 마감(확장 포함 5s) 안에 끝나지 못해 Deadline.
        let mut io = FakeIo::new(false);
        let mut pacer = MediaPacer::new(1, 1, false, io.now);
        assert_eq!(
            pacer.drain(&au(100_000), true, &mut io),
            Err(DrainError::Deadline)
        );
        assert!(io.now <= Duration::from_secs(5));
        assert_eq!(pacer.metrics().deadline_drains, 1);
        assert_eq!(pacer.metrics().completed_aus, 0);
    }

    #[test]
    fn already_cancelled_drain_does_not_even_prepare_or_send() {
        let mut io = FakeIo::new(false);
        io.cancel_at = Some(0);
        let mut pacer = MediaPacer::new(4_000_000, 60, false, io.now);
        assert_eq!(
            pacer.drain(&au(10), true, &mut io),
            Err(DrainError::Cancelled)
        );
        assert_eq!(pacer.metrics().submission_attempts, 0);
        assert_eq!(pacer.metrics().submitted_wire_bytes, 0);
        assert_eq!(pacer.metrics().completed_aus, 0);
    }

    #[test]
    fn bursts_stay_bounded_across_access_units_and_idle_credit() {
        let mut io = FakeIo::new(false);
        let mut pacer = MediaPacer::new(4_000_000, 60, false, io.now);
        let packets = au(1367 * 6);
        for _ in 0..3 {
            pacer.drain(&packets, true, &mut io).unwrap();
        }
        assert!(
            io.now > Duration::ZERO,
            "old loop releases every AU immediately"
        );
        let initial = io
            .sent
            .iter()
            .filter(|(time, _)| *time == Duration::ZERO)
            .count();
        assert!(initial <= 8);
        io.now += Duration::from_secs(3600);
        let idle = io.now;
        let begin = io.sent.len();
        pacer.drain(&au(1367 * 30), true, &mut io).unwrap();
        assert!(
            io.sent[begin..]
                .iter()
                .filter(|(time, _)| *time == idle)
                .count()
                <= 8
        );
        assert!(pacer.metrics().max_burst_packets <= 8);
        assert!(pacer.metrics().max_burst_wire_bytes <= 11_424);
    }
    #[test]
    fn cancellation_after_submission_stops_entire_reference_chain() {
        let mut io = FakeIo::new(false);
        io.cancel_at = Some(3);
        let mut pacer = MediaPacer::new(4_000_000, 60, false, io.now);
        assert_eq!(
            pacer.drain(&au(100_000), true, &mut io),
            Err(DrainError::Cancelled)
        );
        assert_eq!(io.sent.len(), 3);
        assert_eq!(pacer.metrics().completed_aus, 0);
        io.cancel_at = None;
        assert!(pacer.drain(&au(100), true, &mut io).is_err());
        assert_eq!(io.sent.len(), 3);
    }
    #[test]
    fn pacing_wait_is_interruptible_before_the_next_send() {
        let mut io = FakeIo::new(false);
        io.cancel_on_wait = true;
        let mut pacer = MediaPacer::new(4_000_000, 60, false, io.now);
        assert_eq!(
            pacer.drain(&au(100_000), true, &mut io),
            Err(DrainError::Cancelled)
        );
        assert!(io
            .waits
            .iter()
            .all(|wait| *wait <= Duration::from_millis(1)));
        assert_eq!(io.waits.len(), 1);
        assert!(io.sent.len() <= 8);
    }
    #[test]
    fn deadline_after_a_blocking_send_is_terminal_and_not_complete() {
        let mut io = FakeIo::new(false);
        io.send_time = Duration::from_secs(2);
        let mut pacer = MediaPacer::new(4_000_000, 60, false, io.now);
        assert_eq!(
            pacer.drain(&au(100), true, &mut io),
            Err(DrainError::Deadline)
        );
        assert_eq!(pacer.metrics().submitted_packets, 1);
        assert_eq!(pacer.metrics().completed_aus, 0);
        assert_eq!(pacer.metrics().deadline_drains, 1);
    }
    #[test]
    fn would_block_and_short_send_never_complete_or_retry_an_au() {
        for tcp in [false, true] {
            for short in [false, true] {
                let mut io = FakeIo::new(tcp);
                io.short = short;
                if !short {
                    io.failure = Some(io::ErrorKind::WouldBlock);
                }
                let mut pacer = MediaPacer::new(4_000_000, 60, tcp, io.now);
                assert_eq!(
                    pacer.drain(&au(5000), true, &mut io),
                    Err(DrainError::Submission)
                );
                assert_eq!(pacer.metrics().completed_aus, 0);
                assert_eq!(pacer.metrics().submission_attempts, 1);
                assert_eq!(pacer.metrics().submission_failures, 1);
                let cause = serde_json::to_value(pacer.metrics()).unwrap();
                assert_eq!(cause["terminal_cause"]["stage"], "submission");
                assert_eq!(
                    cause["terminal_cause"]["kind"],
                    if short { "ShortWrite" } else { "WouldBlock" }
                );
                assert_eq!(
                    pacer.metrics().unknown_partial_tcp_failures,
                    u64::from(tcp && !short)
                );
                io.short = false;
                io.failure = None;
                assert!(pacer.drain(&au(5000), true, &mut io).is_err());
                assert_eq!(pacer.metrics().submission_attempts, 1);
            }
        }
    }
    #[test]
    fn actual_sealed_data_and_parity_are_charged_for_both_transports() {
        for tcp in [false, true] {
            let packets = au(1367 * 8);
            assert_eq!(packets.len(), 10);
            let mut io = FakeIo::new(tcp);
            let mut pacer = MediaPacer::new(4_000_000, 60, tcp, io.now);
            pacer.drain(&packets, true, &mut io).unwrap();
            // 8*(1367+17+24) + 2*(1367+2+19+24), plus TCP4 per packet.
            assert_eq!(
                pacer.metrics().submitted_wire_bytes,
                14_088 + if tcp { 40 } else { 0 }
            );
            assert_eq!(pacer.metrics().submitted_packets, 10);
            assert_eq!(pacer.metrics().completed_aus, 1);
            assert!(
                io.sent.iter().any(|(_, size)| *size > 1400),
                "Windows plaintext1400 is not sealed ceiling"
            );
        }
    }
    #[test]
    fn remote_fragment_budget_sustains_configured_rate() {
        for bitrate in [4_000_000u32, 50_000_000] {
            let mut io = FakeIo::new(false);
            let mut pacer =
                MediaPacer::with_plaintext_limit(bitrate, 60, false, io.now, wire::REMOTE_DATAGRAM);
            for index in 0..600 {
                let scheduled = Duration::from_secs_f64(index as f64 / 60.0);
                io.now = io.now.max(scheduled);
                let mut packets = wire::media_datagrams_with_limit(
                    1,
                    0,
                    &vec![0; bitrate as usize / 8 / 60],
                    wire::REMOTE_DATAGRAM,
                );
                packets.extend(fec::parity_datagrams_for_media(1, 0, &packets));
                pacer.drain(&packets, true, &mut io).unwrap();
                assert!(io.now.saturating_sub(scheduled) < Duration::from_millis(200));
            }
            assert!(io.now < Duration::from_secs(10));
            assert!(io.sent.iter().all(|(_, bytes)| bytes + 48 <= 1280));
            assert_eq!(pacer.metrics().completed_aus, 600);
        }
    }

    #[test]
    fn sustained_configured_rate_and_large_idrs_do_not_build_permanent_debt() {
        for tcp in [false, true] {
            for bitrate in [4_000_000u32, 50_000_000] {
                let fps = 60;
                let average = bitrate as usize / 8 / fps;
                let mut io = FakeIo::new(tcp);
                let mut pacer = MediaPacer::new(bitrate, fps as u32, tcp, io.now);
                for index in 0..600 {
                    let scheduled = Duration::from_secs_f64(index as f64 / 60.0);
                    io.now = io.now.max(scheduled);
                    // An8x IDR, paid back by7 smaller AUs per2s; same payload rate.
                    let size = match index % 120 {
                        0 => average * 8,
                        1..=14 => average / 2,
                        _ => average,
                    };
                    pacer.drain(&au(size), true, &mut io).unwrap();
                    assert!(io.now.saturating_sub(scheduled) < Duration::from_millis(200));
                }
                assert!(io.now < Duration::from_secs(10));
                assert_eq!(pacer.metrics().completed_aus, 600);
            }
        }
    }
    #[test]
    fn excessive_idr_drains_within_budget_based_deadline() {
        // 2MB IDR @4Mbps는 예산 산정(≈4.1s)으로 마감이 늘어나 완전히 배출된다
        // (2026-09-14 변경 — 마감 사망이 재연결 폭풍을 만들었기 때문). 그래도
        // 예산 밖 드레인은 여전히 Deadline으로 죽는다(위 bitrate=1 사례).
        let mut io = FakeIo::new(false);
        let mut pacer = MediaPacer::new(4_000_000, 60, false, io.now);
        pacer.drain(&au(2_000_000), true, &mut io).unwrap();
        assert_eq!(pacer.metrics().completed_aus, 1);
        assert_eq!(pacer.metrics().deadline_extensions, 1);
        assert!(io.now < Duration::from_secs(6));
        // 정상 크기 AU는 여전히 즉시 흐른다.
        pacer.drain(&au(1367), true, &mut io).unwrap();
        assert_eq!(pacer.metrics().completed_aus, 2);
    }
}
