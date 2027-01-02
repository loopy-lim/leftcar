//! Loss- and delay-driven bitrate and FEC adaptation for the Windows/Linux
//! UDP media path — the counterpart of the macOS shim's adaptive bitrate and
//! UDP stability ladder. One decision per receiver-feedback window (~1 s).
//!
//! Signals, strongest first:
//! - **hard**: the pacer failed to submit (socket refused) → cut 40% at once;
//! - **loss**: the viewer reported incomplete access units or frame gaps, or
//!   asked for a retransmit → hold, then cut 20% per two lossy windows while
//!   raising FEC parity one step (2 → 3 → 4);
//! - **delay**: the RTT rose well above its recent minimum (bufferbloat
//!   arrives before loss) → hold, then cut 20% per two delayed windows;
//! - **clean**: three clean windows raise the rate 1/16 toward the ceiling;
//!   five clean windows lower FEC parity one step.
//!
//! Cuts are immediate and large, raises are slow and small, so a congested
//! link settles instead of oscillating (the macOS "cut → raise → collapse"
//! lesson in docs/research/2026-11-24-host-4k-congestion-collapse.md).
// Windows compiles this module but does not wire it yet; keep it compiled so shared edits type-check there.
#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

use std::time::Duration;

/// Receiver counters for one window, as deltas since the previous window.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct WindowObservation {
    pub incomplete_aus: u32,
    pub frame_gaps: u32,
    pub stale_frames: u32,
    pub retransmit_requests: u32,
    pub send_failures: u32,
    pub rtt_ms: Option<u32>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct AdaptiveConfig {
    pub initial_bitrate: u32,
    pub floor_bitrate: u32,
    pub ceiling_bitrate: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AdaptiveReason {
    Hold,
    Raise,
    LossHold,
    LossCut,
    DelayHold,
    DelayCut,
    HardCut,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AdaptiveDecision {
    pub bitrate: u32,
    /// Parity shards per full eight-fragment FEC group (2 to 4).
    pub fec_parity: usize,
    pub reason: AdaptiveReason,
}

/// Windows with loss before a cut; a single loss is held, not punished.
const LOSS_WINDOWS_PER_CUT: u32 = 2;
const DELAY_WINDOWS_PER_CUT: u32 = 2;
/// Clean windows before a raise, and before FEC parity steps back down.
const CLEAN_WINDOWS_PER_RAISE: u32 = 3;
const CLEAN_WINDOWS_PER_PARITY_STEP: u32 = 5;
/// Cut and raise factors (percent).
const HARD_CUT_PERCENT: u64 = 60;
const CUT_PERCENT: u64 = 80;
const RAISE_PERCENT: u64 = 106;
pub(crate) const MIN_FULL_GROUP_PARITY: usize = crate::fec::DEFAULT_FULL_GROUP_PARITY;
pub(crate) const MAX_FULL_GROUP_PARITY: usize = fec_core::MAX_PARITY_SHARDS;
/// RTT must exceed the recent minimum by this much (and by half of it)
/// before it counts as delay.
const DELAY_THRESHOLD_MIN_MS: u32 = 20;
const RTT_FLOOR_WINDOWS: usize = 6;

pub(crate) struct AdaptiveController {
    config: AdaptiveConfig,
    bitrate: u32,
    fec_parity: usize,
    loss_streak: u32,
    delay_streak: u32,
    clean_streak: u32,
    /// Clean windows since the last FEC parity step (independent of the
    /// raise ladder, which resets its own streak on every raise).
    parity_clean_streak: u32,
    /// Recent RTT minima (oldest first); the shortest is the path baseline.
    rtt_floor: Vec<u32>,
}

impl AdaptiveController {
    pub(crate) fn new(config: AdaptiveConfig) -> Self {
        let bitrate = config
            .initial_bitrate
            .clamp(config.floor_bitrate, config.ceiling_bitrate);
        Self {
            config,
            bitrate,
            fec_parity: MIN_FULL_GROUP_PARITY,
            loss_streak: 0,
            delay_streak: 0,
            clean_streak: 0,
            parity_clean_streak: 0,
            rtt_floor: Vec::new(),
        }
    }

    pub(crate) fn decision(&self) -> AdaptiveDecision {
        AdaptiveDecision {
            bitrate: self.bitrate,
            fec_parity: self.fec_parity,
            reason: AdaptiveReason::Hold,
        }
    }

    pub(crate) fn config(&self) -> AdaptiveConfig {
        self.config
    }

    fn rtt_floor(&self) -> Option<u32> {
        self.rtt_floor.iter().min().copied()
    }

    fn is_delayed(&self, rtt_ms: Option<u32>) -> bool {
        let Some(rtt) = rtt_ms else {
            return false;
        };
        let Some(floor) = self.rtt_floor() else {
            return false;
        };
        rtt > floor.saturating_add(DELAY_THRESHOLD_MIN_MS.max(floor / 2))
    }

    fn cut(&mut self, percent: u64, reason: AdaptiveReason) -> AdaptiveReason {
        self.bitrate = (u64::from(self.bitrate) * percent / 100).clamp(
            self.config.floor_bitrate.into(),
            self.config.ceiling_bitrate.into(),
        ) as u32;
        self.clean_streak = 0;
        reason
    }

    /// Fold one feedback window into the rate and parity decision.
    pub(crate) fn observe(&mut self, window: WindowObservation) -> AdaptiveDecision {
        if let Some(rtt) = window.rtt_ms {
            if self.rtt_floor.len() == RTT_FLOOR_WINDOWS {
                self.rtt_floor.remove(0);
            }
            self.rtt_floor.push(rtt);
        }
        let loss = window.incomplete_aus + window.frame_gaps + window.retransmit_requests > 0;
        let delayed = self.is_delayed(window.rtt_ms) || window.stale_frames > 0;

        let reason = if window.send_failures > 0 {
            self.loss_streak = 0;
            self.delay_streak = 0;
            self.fec_parity = (self.fec_parity + 1).min(MAX_FULL_GROUP_PARITY);
            self.cut(HARD_CUT_PERCENT, AdaptiveReason::HardCut)
        } else if loss {
            self.delay_streak = 0;
            self.clean_streak = 0;
            self.parity_clean_streak = 0;
            self.fec_parity = (self.fec_parity + 1).min(MAX_FULL_GROUP_PARITY);
            self.loss_streak += 1;
            if self.loss_streak >= LOSS_WINDOWS_PER_CUT {
                self.loss_streak = 0;
                self.cut(CUT_PERCENT, AdaptiveReason::LossCut)
            } else {
                AdaptiveReason::LossHold
            }
        } else if delayed {
            self.loss_streak = 0;
            self.clean_streak = 0;
            self.parity_clean_streak = 0;
            self.delay_streak += 1;
            if self.delay_streak >= DELAY_WINDOWS_PER_CUT {
                self.delay_streak = 0;
                self.cut(CUT_PERCENT, AdaptiveReason::DelayCut)
            } else {
                AdaptiveReason::DelayHold
            }
        } else {
            self.loss_streak = 0;
            self.delay_streak = 0;
            self.clean_streak += 1;
            self.parity_clean_streak += 1;
            let mut reason = AdaptiveReason::Hold;
            if self.fec_parity > MIN_FULL_GROUP_PARITY
                && self.parity_clean_streak >= CLEAN_WINDOWS_PER_PARITY_STEP
            {
                self.fec_parity -= 1;
                self.parity_clean_streak = 0;
            }
            if self.clean_streak >= CLEAN_WINDOWS_PER_RAISE
                && self.bitrate < self.config.ceiling_bitrate
            {
                self.bitrate = ((u64::from(self.bitrate) * RAISE_PERCENT)
                    .div_ceil(100)
                    .min(u64::from(self.config.ceiling_bitrate)))
                    as u32;
                self.clean_streak = 0;
                reason = AdaptiveReason::Raise;
            }
            reason
        };
        self.decision_with(reason)
    }

    fn decision_with(&self, reason: AdaptiveReason) -> AdaptiveDecision {
        AdaptiveDecision {
            bitrate: self.bitrate,
            fec_parity: self.fec_parity,
            reason,
        }
    }
}

/// CBR target a stream starts with. H.264 keeps the historical
/// `width × height × fps / 10` budget; HEVC reaches the same picture at about
/// 70% of it on the same wire.
pub(crate) fn initial_bitrate(
    width: u32,
    height: u32,
    fps: u32,
    codec: crate::wire::VideoCodec,
) -> u32 {
    let pixels_per_second = u64::from(width) * u64::from(height) * u64::from(fps.max(1));
    let (divisor, min, max) = match codec {
        crate::wire::VideoCodec::H264 => (10, 4_000_000u64, 50_000_000),
        crate::wire::VideoCodec::Hevc => (14, 3_000_000, 40_000_000),
    };
    (pixels_per_second / divisor).clamp(min, max) as u32
}

/// Rate range around the initial target: the floor keeps the picture alive
/// on a collapsed link, the ceiling leaves room to recover quality.
pub(crate) fn adaptive_config(initial_bitrate: u32) -> AdaptiveConfig {
    AdaptiveConfig {
        initial_bitrate,
        floor_bitrate: (initial_bitrate / 4).clamp(2_000_000, 6_000_000),
        ceiling_bitrate: initial_bitrate
            .saturating_mul(3)
            .div_ceil(2)
            .min(match initial_bitrate {
                0..=30_000_000 => 45_000_000,
                _ => 80_000_000,
            }),
    }
}

/// How long a controller window lasts; one decision per window.
pub(crate) const ADAPTIVE_WINDOW: Duration = Duration::from_secs(1);

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> AdaptiveConfig {
        adaptive_config(12_400_000)
    }

    fn clean(rtt: Option<u32>) -> WindowObservation {
        WindowObservation {
            rtt_ms: rtt,
            ..WindowObservation::default()
        }
    }

    #[test]
    fn initial_bitrate_keeps_the_h264_budget_and_saves_hevc_bits() {
        assert_eq!(
            initial_bitrate(1920, 1080, 60, crate::wire::VideoCodec::H264),
            12_441_600
        );
        assert_eq!(
            initial_bitrate(1920, 1080, 60, crate::wire::VideoCodec::Hevc),
            8_886_857
        );
        assert_eq!(
            initial_bitrate(3840, 2160, 60, crate::wire::VideoCodec::H264),
            49_766_400
        );
        assert_eq!(
            initial_bitrate(3840, 2160, 60, crate::wire::VideoCodec::Hevc),
            35_547_428
        );
        assert_eq!(
            initial_bitrate(320, 240, 30, crate::wire::VideoCodec::H264),
            4_000_000
        );
        assert_eq!(
            initial_bitrate(7680, 4320, 60, crate::wire::VideoCodec::Hevc),
            40_000_000
        );
        let range = adaptive_config(12_400_000);
        assert_eq!(range.floor_bitrate, 3_100_000);
        assert_eq!(range.ceiling_bitrate, 18_600_000);
        assert_eq!(adaptive_config(49_766_400).floor_bitrate, 6_000_000);
        assert_eq!(adaptive_config(49_766_400).ceiling_bitrate, 74_649_600);
    }

    #[test]
    fn clean_windows_raise_slowly_to_the_ceiling_and_never_above() {
        let mut controller = AdaptiveController::new(config());
        assert_eq!(controller.decision().bitrate, 12_400_000);
        let mut raised = 0;
        for _ in 0..200 {
            let decision = controller.observe(clean(Some(5)));
            assert!(decision.bitrate <= 18_600_000);
            if decision.reason == AdaptiveReason::Raise {
                raised += 1;
            }
        }
        assert_eq!(controller.decision().bitrate, 18_600_000);
        // ~1/16 per raise: 12.4 → 18.6 needs about seven raises.
        assert!((6..=9).contains(&raised), "unexpected raise count {raised}");
    }

    #[test]
    fn a_single_lossy_window_holds_and_two_in_a_row_cut_twenty_percent() {
        let mut controller = AdaptiveController::new(config());
        let loss = WindowObservation {
            incomplete_aus: 1,
            rtt_ms: Some(5),
            ..WindowObservation::default()
        };
        let held = controller.observe(loss);
        assert_eq!(held.reason, AdaptiveReason::LossHold);
        assert_eq!(held.bitrate, 12_400_000);
        assert_eq!(held.fec_parity, 3);
        let cut = controller.observe(loss);
        assert_eq!(cut.reason, AdaptiveReason::LossCut);
        assert_eq!(cut.bitrate, 9_920_000);
        assert_eq!(cut.fec_parity, 4);
        // A clean window between losses restarts the streak.
        assert_eq!(
            controller.observe(clean(Some(5))).reason,
            AdaptiveReason::Hold
        );
        assert_eq!(controller.observe(loss).reason, AdaptiveReason::LossHold);
    }

    #[test]
    fn rtt_growth_cuts_before_loss_and_recovers_after() {
        let mut controller = AdaptiveController::new(config());
        // Two samples establish the 10 ms baseline without a raise.
        for _ in 0..2 {
            controller.observe(clean(Some(10)));
        }
        let slow = clean(Some(60));
        assert_eq!(controller.observe(slow).reason, AdaptiveReason::DelayHold);
        assert_eq!(controller.observe(slow).reason, AdaptiveReason::DelayCut);
        assert_eq!(controller.decision().bitrate, 9_920_000);
        // The baseline is learned only from what was actually observed: a
        // path that stays at 60ms stops counting as delay once the recent
        // minima no longer contain 10ms, and then raises resume.
        let mut settled = None;
        for window in 0..RTT_FLOOR_WINDOWS + 2 {
            let reason = controller.observe(clean(Some(60))).reason;
            if !matches!(reason, AdaptiveReason::DelayHold | AdaptiveReason::DelayCut) {
                settled = Some(window);
                break;
            }
        }
        let window = settled.expect("a stable RTT must stop counting as delay");
        // Six 60ms samples are needed to age the 10ms ones out; two arrived
        // as the delayed windows above, so the fourth further one settles.
        assert_eq!(window, RTT_FLOOR_WINDOWS - 3);
        // One more cut while the old baseline was still inside the window.
        assert_eq!(controller.decision().bitrate, 9_920_000 * 80 / 100);
        // Stale frames without any RTT sample count as delay too.
        let mut blind = AdaptiveController::new(config());
        assert_eq!(
            blind
                .observe(WindowObservation {
                    stale_frames: 2,
                    ..WindowObservation::default()
                })
                .reason,
            AdaptiveReason::DelayHold
        );
    }

    #[test]
    fn send_failures_cut_hard_and_lift_parity_at_once() {
        let mut controller = AdaptiveController::new(config());
        let decision = controller.observe(WindowObservation {
            send_failures: 1,
            rtt_ms: Some(5),
            ..WindowObservation::default()
        });
        assert_eq!(decision.reason, AdaptiveReason::HardCut);
        assert_eq!(decision.bitrate, 7_440_000);
        assert_eq!(decision.fec_parity, 3);
    }

    #[test]
    fn parity_steps_back_down_after_clean_windows_and_the_floor_holds() {
        let mut controller = AdaptiveController::new(adaptive_config(2_400_000));
        assert_eq!(controller.config().floor_bitrate, 2_000_000);
        for _ in 0..10 {
            controller.observe(WindowObservation {
                send_failures: 1,
                ..WindowObservation::default()
            });
        }
        assert_eq!(controller.decision().bitrate, 2_000_000, "floor holds");
        assert_eq!(controller.decision().fec_parity, 4);
        let mut steps = Vec::new();
        for _ in 0..12 {
            let decision = controller.observe(clean(None));
            if decision.fec_parity < *steps.last().unwrap_or(&4) {
                steps.push(decision.fec_parity);
            }
        }
        assert_eq!(steps, vec![3, 2]);
    }

    #[test]
    fn retransmit_requests_count_as_loss_evidence() {
        let mut controller = AdaptiveController::new(config());
        let mut first = None;
        for _ in 0..2 {
            let decision = controller.observe(WindowObservation {
                retransmit_requests: 1,
                rtt_ms: Some(5),
                ..WindowObservation::default()
            });
            first = Some(decision);
        }
        assert_eq!(first.unwrap().reason, AdaptiveReason::LossCut);
    }
}
