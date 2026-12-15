pub mod aoap;
pub mod aoap_control;
pub mod aoap_proxy;
pub mod audit;
pub mod backend;
pub mod bootstrap;
pub mod clipboard;
pub mod control;
pub mod fec;
#[cfg(target_os = "macos")]
pub mod ffi;
pub mod file_transfer;
pub mod identity;
#[cfg(any(target_os = "linux", target_os = "windows", test))]
mod input_gate;
pub mod km;
#[cfg(target_os = "linux")]
pub mod linux_backend;
#[cfg(any(target_os = "linux", target_os = "windows", test))]
mod media_adaptive;
#[cfg(any(target_os = "linux", target_os = "windows", test))]
mod media_feedback;
pub mod media_pacing;
#[cfg(any(target_os = "linux", target_os = "windows", test))]
mod media_retransmit;
#[cfg(any(target_os = "linux", target_os = "windows", test))]
mod media_sender;
pub mod pairing;
pub mod panel;
pub mod panel_client;
pub mod relay;
pub mod settings;
pub mod source_grants;
mod state_profile;
#[cfg(any(target_os = "windows", test))]
mod tcp_media;
pub mod upnp;
pub mod virtual_display;
pub mod window_metrics;
#[cfg(target_os = "windows")]
pub mod windows_backend;
pub mod wire;

use bootstrap::{local_lan_ip, tailscale_ip};
use std::sync::Arc;

/// Preferred control-plane port. If it is already occupied, the Host binds an
/// OS-assigned port and advertises that actual endpoint through mDNS and QR.
const PREFERRED_CONTROL_PORT: u16 = 7777;

fn build_virtual_display_status(
    server: &Arc<control::ControlServer>,
    manager: &Arc<virtual_display::VirtualDisplayManager>,
) -> virtual_display::VirtualDisplayStatusPublic {
    // 상태 폴링에 idle 해제 재시도를 결합한다(report §6 수정안 1·2).
    server.poll_virtual_display_idle_release();
    // G-3: 상태 조회 경로에서도 좀비 가상 디스플레이를 탐지·복구한다.
    // 내부에 최소 간격 백오프(30s)와 try_lock이 있어 2초 폴링마다 브리지
    // 스캔이 돌거나 진행 중인 create/remove와 겹치지 않는다. 완전히
    // 사라지지 못한 좀비는 last_removed로 승격되어 removalPending으로
    // 보고된다 — UI가 좀비를 '만들기'가 아니라 제거 진행 상태로 보게 한다.
    manager.recover_stale_if_due();
    manager.public_status(server.latest_viewer_metrics().map(|metrics| {
        virtual_display::ViewerDisplayMetrics {
            physical_width: metrics.physical_width,
            physical_height: metrics.physical_height,
            density_dpi: metrics.density_dpi,
        }
    }))
}

/// 기존 화면 권한에 새 가상 디스플레이를 얹은 목록. 미검토이거나 권한이 비어
/// 있으면(명시적 거부) None — 이 기기에 자동 승인은 일어나지 않는다.
pub(crate) fn grants_with_virtual_source(
    current: &[String],
    review_required: bool,
    source_id: &str,
) -> Option<Vec<String>> {
    if review_required || current.is_empty() {
        return None;
    }
    let mut ids = current.to_vec();
    if !ids.iter().any(|id| id == source_id) {
        ids.push(source_id.to_owned());
    }
    ids.sort();
    ids.dedup();
    Some(ids)
}

#[cfg(test)]
mod virtual_grant_tests {
    use super::grants_with_virtual_source;

    #[test]
    fn appends_new_source_to_reviewed_devices() {
        let ids = vec!["macos:display:b".to_string(), "macos:display:a".to_string()];
        let next = grants_with_virtual_source(&ids, false, "macos:virtual:v1").unwrap();
        assert_eq!(
            next,
            vec!["macos:display:a", "macos:display:b", "macos:virtual:v1"]
        );
        // 이미 있으면 그대로다.
        assert_eq!(
            grants_with_virtual_source(&next, false, "macos:virtual:v1").unwrap(),
            next
        );
    }

    #[test]
    fn never_grants_to_unreviewed_or_denied_devices() {
        let ids = ["macos:display:a".to_string()];
        assert!(
            grants_with_virtual_source(&[], true, "v").is_none(),
            "미검토"
        );
        assert!(
            grants_with_virtual_source(&ids, true, "v").is_none(),
            "미검토"
        );
        // 검토 후 비워 둔 권한은 거부다 — 채우지 않는다.
        assert!(grants_with_virtual_source(&[], false, "v").is_none());
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn occupied_control_port_falls_back_to_an_available_port() {
        let occupied = std::net::TcpListener::bind(("0.0.0.0", 0)).unwrap();
        let occupied_port = occupied.local_addr().unwrap().port();

        let (_fallback, actual_port) =
            crate::bootstrap::bind_control_listener_at(occupied_port).unwrap();

        assert_ne!(actual_port, occupied_port);
        assert_ne!(actual_port, 0);
    }
}
