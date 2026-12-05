use crate::i18n::Lang;
use std::time::{Duration, Instant};

const APPROVAL_WINDOW: Duration = Duration::from_secs(60);

#[derive(Default)]
pub(super) enum Control {
    #[default]
    Off,
    Pending(Instant),
    On,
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
    pub(super) fn label(&self, l: Lang) -> &str {
        match self {
            Self::On => l.text("제어 켜짐", "Control on"),
            Self::Off => l.text("제어 꺼짐", "View only"),
            Self::Pending(_) => l.text("제어 승인 대기 중", "Awaiting control approval"),
            Self::Expired => l.text("제어 요청이 만료되었습니다.", "Control request expired."),
            Self::Failed(reason) => reason,
        }
    }
    pub(super) fn action(&self, l: Lang) -> Option<&'static str> {
        match self {
            Self::Off => Some(l.text("→  제어 요청", "→  Request control")),
            Self::Expired | Self::Failed(_) => Some(l.text("→  다시 요청", "→  Request again")),
            Self::On | Self::Pending(_) => None,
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
        assert_eq!(control.label(Lang::Ko), "제어 승인 대기 중");
        assert!(control.action(Lang::Ko).is_none());
        control.tick(now + APPROVAL_WINDOW);
        assert_eq!(control.label(Lang::Ko), "제어 요청이 만료되었습니다.");
        assert_eq!(control.action(Lang::Ko), Some("→  다시 요청"));
    }
}
