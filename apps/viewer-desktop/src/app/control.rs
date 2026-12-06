use crate::i18n::Lang;
use std::time::{Duration, Instant};

const APPROVAL_WINDOW: Duration = Duration::from_secs(60);

#[derive(Default)]
pub(super) enum Control {
    #[default]
    Off,
    Pending(Instant),
    On,
    Releasing,
    ReleaseFailed(String),
    Expired,
    Failed(String),
}

impl Control {
    pub(super) fn requested(now: Instant) -> Self {
        Self::Pending(now + APPROVAL_WINDOW)
    }
    pub(super) fn tick(&mut self, now: Instant) {
        if matches!(self, Self::Pending(until) if now >= *until) {
            *self = Self::Expired;
        }
    }
    pub(super) fn status(&self, l: Lang, wide: bool) -> Option<&'static str> {
        match self {
            Self::Off if wide => Some(l.text("제어 꺼짐", "View only")),
            Self::Pending(_) => Some(l.text("제어 승인 대기 중", "Awaiting control approval")),
            Self::Releasing => Some(l.text("제어 끄는 중…", "Turning off control…")),
            Self::ReleaseFailed(_) => Some(l.text("꺼짐 확인 안 됨", "Turn-off not confirmed")),
            Self::Expired if wide => {
                Some(l.text("제어 요청이 만료되었습니다.", "Control request expired."))
            }
            _ => None,
        }
    }
    pub(super) fn hint(&self, l: Lang) -> Option<&'static str> {
        matches!(self, Self::Pending(_))
            .then(|| l.text("컴퓨터에서 승인해 주세요", "Approve it on the computer"))
    }
    pub(super) fn action(&self, l: Lang) -> Option<&'static str> {
        match self {
            Self::Off => Some(l.text("→  제어 요청", "→  Request control")),
            Self::Expired | Self::Failed(_) => Some(l.text("→  다시 요청", "→  Request again")),
            Self::On => Some(l.text("■  제어 끄기", "■  Turn off control")),
            Self::ReleaseFailed(_) => Some(l.text("■  다시 끄기", "■  Retry turn-off")),
            Self::Releasing | Self::Pending(_) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pending_control_shows_approval_instead_of_resend() {
        let now = Instant::now();
        let mut control = Control::requested(now);
        assert_eq!(control.status(Lang::Ko, false), Some("제어 승인 대기 중"));
        assert_eq!(control.hint(Lang::Ko), Some("컴퓨터에서 승인해 주세요"));
        assert_eq!(control.hint(Lang::En), Some("Approve it on the computer"));
        assert!(control.action(Lang::Ko).is_none());
        control.tick(now + APPROVAL_WINDOW);
        assert_eq!(
            control.status(Lang::Ko, true),
            Some("제어 요청이 만료되었습니다.")
        );
        assert!(control.hint(Lang::Ko).is_none());
        assert_eq!(control.action(Lang::Ko), Some("→  다시 요청"));
    }
}
