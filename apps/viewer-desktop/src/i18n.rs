#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    Ko,
    En,
}

impl Lang {
    pub fn system() -> Self {
        let locale = ["LC_ALL", "LC_MESSAGES", "LANG"]
            .iter()
            .find_map(|key| std::env::var(key).ok().filter(|v| !v.is_empty()))
            .unwrap_or_default();
        if locale.to_lowercase().starts_with("en") {
            Self::En
        } else {
            Self::Ko
        }
    }
    pub fn text(self, ko: &'static str, en: &'static str) -> &'static str {
        match self {
            Self::Ko => ko,
            Self::En => en,
        }
    }
    pub fn add(self) -> &'static str {
        self.text("＋  컴퓨터 추가", "+  Add computer")
    }
    pub fn computers(self) -> &'static str {
        self.text("내 컴퓨터", "Computers")
    }
    pub fn connect(self) -> &'static str {
        self.text("→  연결", "→  Connect")
    }
    pub fn retry(self) -> &'static str {
        self.text("→  다시 시도", "→  Retry")
    }
    pub fn wait(self) -> &'static str {
        self.text(
            "컴퓨터에서 연결 요청을 승인해 주세요.",
            "Approve the connection request on the computer.",
        )
    }
    pub fn problem(self, reason: String, h264_only: bool) -> String {
        let text = match reason.as_str() {
            "HostForced" | "HostStopped" => self.text(
                "컴퓨터에서 화면 공유를 종료했습니다.",
                "The computer stopped sharing this display.",
            ),
            "HealthCheck" => self.text(
                "컴퓨터에서 연결 응답을 받지 못했습니다.",
                "The computer stopped receiving a response.",
            ),
            "stopped" => self.text("화면 공유가 종료되었습니다.", "Display sharing ended."),
            s if s.contains("unauthorized") => self.text(
                "컴퓨터에서 다시 페어링해 주세요.",
                "Pair with the computer again.",
            ),
            "invalid pairing QR payload" => self.text(
                "연결 링크 전체를 다시 붙여넣어 주세요.",
                "Paste the complete pairing link again.",
            ),
            s if s.contains("pairing failed") || s.contains("errPairingCodeInvalid") => {
                self.invalid()
            }
            s if h264_only && s.to_lowercase().contains("hevc") => self.text(
                "HEVC 화면을 열 수 없습니다. 이 뷰어에서는 H.264를 사용해 주세요.",
                "Cannot open the HEVC stream. This viewer requires H.264.",
            ),
            s if s.to_ascii_lowercase().contains("hevc") && s.contains("H.264만") => self.text(
                "디코더가 이 HEVC 스트림을 지원하지 않습니다.",
                "The decoder does not support this HEVC stream.",
            ),
            _ => return reason,
        };
        text.into()
    }
    pub fn invalid(self) -> &'static str {
        self.text(
            "코드가 틀렸거나 만료되었습니다. 컴퓨터에서 새 코드를 만든 뒤 입력하세요.",
            "The code is incorrect or expired. Create a new code on the computer and enter it here.",
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_pairing_code_explains_how_to_recover() {
        assert_eq!(
            Lang::Ko.problem("errPairingCodeInvalid".into(), false),
            "코드가 틀렸거나 만료되었습니다. 컴퓨터에서 새 코드를 만든 뒤 입력하세요."
        );
    }

    #[test]
    fn engine_errors_are_localized_in_both_languages() {
        let unauthorized = "unauthorized: 다시 페어링해 주세요.".to_string();
        assert_eq!(
            Lang::En.problem(unauthorized.clone(), false),
            "Pair with the computer again."
        );
        assert_eq!(
            Lang::Ko.problem(unauthorized, false),
            "컴퓨터에서 다시 페어링해 주세요."
        );
        let hevc = "HEVC 스트림은 지원하지 않습니다. 이 빌드는 H.264만 디코딩합니다.".to_string();
        assert_eq!(
            Lang::En.problem(hevc, false),
            "The decoder does not support this HEVC stream."
        );
    }
}
