//! Leftcar desktop host (Tauri 2) — control server + capture orchestration.
//!
//! Design: docs/plans/2026-08-18-rn-tauri-rebuild-design.md

pub mod aoap;
pub mod aoap_control;
pub mod aoap_proxy;
pub mod audit;
pub mod backend;
pub mod bootstrap;
pub mod clipboard;
pub mod control;
mod dashboard;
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

mod viewer;

use bootstrap::{local_lan_ip, tailscale_ip, warm_display_catalog};
use std::sync::Arc;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::WebviewUrl;
use tauri::{Manager, WindowEvent};

/// Preferred control-plane port. If it is already occupied, the Host binds an
/// OS-assigned port and advertises that actual endpoint through mDNS and QR.
const PREFERRED_CONTROL_PORT: u16 = 7777;

#[derive(Clone, Copy)]
enum DashboardPresentation {
    Hidden,
    Visible,
}

#[cfg(any(target_os = "macos", test))]
fn dock_visibility_for_dashboard(presentation: DashboardPresentation) -> bool {
    matches!(presentation, DashboardPresentation::Visible)
}

#[cfg(target_os = "macos")]
fn activation_policy_for_dashboard(presentation: DashboardPresentation) -> tauri::ActivationPolicy {
    if dock_visibility_for_dashboard(presentation) {
        tauri::ActivationPolicy::Regular
    } else {
        tauri::ActivationPolicy::Accessory
    }
}

fn set_dashboard_dock_visibility(app: &tauri::AppHandle, presentation: DashboardPresentation) {
    #[cfg(target_os = "macos")]
    if let Err(error) = app.set_activation_policy(activation_policy_for_dashboard(presentation)) {
        eprintln!("Leftcar Host activation policy update failed: {error}");
    }
    #[cfg(not(target_os = "macos"))]
    let _ = (app, presentation);
}

impl dashboard::DashboardWindow for tauri::WebviewWindow {
    type Error = tauri::Error;

    fn show(&self) -> Result<(), Self::Error> {
        tauri::WebviewWindow::show(self)
    }

    fn unminimize(&self) -> Result<(), Self::Error> {
        tauri::WebviewWindow::unminimize(self)
    }

    fn restore_dock(&self) {
        set_dashboard_dock_visibility(self.app_handle(), DashboardPresentation::Visible);
    }

    fn focus(&self) -> Result<(), Self::Error> {
        self.set_focus()
    }
}

fn show_dashboard(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        if let Err(error) = dashboard::restore(&window) {
            eprintln!("Leftcar Host dashboard restore failed: {error}");
        }
    }
}

#[derive(Clone, Copy)]
struct ControlEndpoint {
    port: u16,
}

fn fatal_startup_error(message: String) -> ! {
    eprintln!("Leftcar Host startup failed: {message}");
    let _ = rfd::MessageDialog::new()
        .set_title("Leftcar Host")
        .set_level(rfd::MessageLevel::Error)
        .set_description(&message)
        .show();
    std::process::exit(1);
}

/// Debug binaries built by `tauri dev` (or a plain `cargo build`) load
/// `build.devUrl` (http://localhost:1420, tauri.conf.json) instead of the
/// bundled `frontendDist`. Running such a binary without the Vite dev server
/// (e.g. executing `target/debug/leftcar-host-desktop` directly) leaves the
/// webview on a silently blank window — users report "the app opens an empty
/// window". Fail fast with instructions instead.
#[cfg(debug_assertions)]
fn ensure_debug_dev_server_available() {
    if !tauri::is_dev() {
        return;
    }
    const DEV_SERVER_PORT: u16 = 1420;
    // localhost는 환경에 따라 127.0.0.1(IPv4) 또는 ::1(IPv6) 한쪽으로만
    // resolve·리슨된다(vite는 [::1]:1420만 여는 경우가 있다). 양쪽 loopback을
    // 모두 probe해 하나라도 도달하면 dev server가 살아 있는 것으로 본다.
    if dev_server_reachable_on_any(&loopback_candidates(DEV_SERVER_PORT)) {
        return;
    }
    fatal_startup_error(format!(
        "디버그 빌드는 Vite dev server(localhost:{DEV_SERVER_PORT})가 실행 중이어야 합니다.\n\
         `bun run tauri dev`로 실행하거나, 배포용 실행은 `bun run dev:host:macos`를 사용하세요.\n\
         (Debug builds require the Vite dev server; run `bun run tauri dev`.)"
    ));
}

#[cfg(any(debug_assertions, test))]
fn loopback_candidates(port: u16) -> Vec<std::net::SocketAddr> {
    let mut candidates = vec![
        std::net::SocketAddr::new(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST), port),
        std::net::SocketAddr::new(std::net::IpAddr::V6(std::net::Ipv6Addr::LOCALHOST), port),
    ];
    if let Ok(resolved) = std::net::ToSocketAddrs::to_socket_addrs(&("localhost", port)) {
        for addr in resolved {
            if !candidates.contains(&addr) {
                candidates.push(addr);
            }
        }
    }
    candidates
}

#[cfg(any(debug_assertions, test))]
fn dev_server_reachable_on_any(addrs: &[std::net::SocketAddr]) -> bool {
    addrs.iter().copied().any(probe_dev_server_with_retries)
}

#[cfg(any(debug_assertions, test))]
fn probe_dev_server_with_retries(addr: std::net::SocketAddr) -> bool {
    for _ in 0..10 {
        if std::net::TcpStream::connect_timeout(&addr, std::time::Duration::from_millis(500))
            .is_ok()
        {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    false
}

#[tauri::command]
fn get_view_settings(
    settings: tauri::State<'_, Arc<settings::SharedSettings>>,
) -> settings::ViewSettings {
    settings.get().view_settings()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(debug_assertions)]
    ensure_debug_dev_server_available();
    #[cfg(target_os = "linux")]
    let services = match bootstrap::platform_backend() {
        Ok(backend) => bootstrap::start_host_services_with_backend(|| Ok(backend)).map(Some),
        Err(error) => {
            eprintln!("Screen sharing unavailable: {error}. Opening Leftcar in viewing mode.");
            Ok(None)
        }
    };
    #[cfg(not(target_os = "linux"))]
    let services = bootstrap::start_host_services().map(Some);
    let services = services.unwrap_or_else(|message| fatal_startup_error(message));
    let mut context = tauri::generate_context!();
    if services.is_none() {
        context.config_mut().app.windows.clear();
    }

    tauri::Builder::default()
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(viewer::plugin())
        .invoke_handler(viewer::guard(tauri::generate_handler![
            viewer::unikit_contract_hash,
            viewer::unikit_dispatch,
            get_status,
            list_input_requests,
            get_host_platform,
            viewer::viewer_open_hub,
            viewer::hub::viewer_computers,
            viewer::hub::viewer_forget_computer,
            viewer::hub::viewer_discover,
            viewer::hub::viewer_pair,
            viewer::hub::viewer_cancel_pair,
            viewer::hub::viewer_catalog,
            viewer::viewer_open_display,
            viewer::viewer_close_display,
            viewer::viewer_control,
            viewer::input::viewer_input,
            viewer::canvas::viewer_frame,
            viewer::canvas::viewer_pointer,
            viewer::viewer_set_capture,
            viewer::viewer_set_bar,
            viewer::viewer_set_video_visible,
            viewer::viewer_set_policy,
            viewer::viewer_fullscreen,
            viewer::viewer_always_on_top,
            viewer::viewer_subscribe,
            viewer::viewer_window_state,
            viewer::viewer_close_window,
            viewer::viewer_udp_ports,
            viewer::viewer_set_udp_ports,
            get_view_settings,
            viewer::update_view_settings,
            get_control_port,
            get_lan_ip,
            get_input_permission,
            get_km_status,
            get_km_consent,
            set_km_consent,
            request_input_permission,
            get_screen_permission,
            open_system_settings,
            set_session_input,
            set_session_quality,
            force_stop_session,
            begin_pairing,
            cancel_pairing,
            list_pending_pairings,
            approve_pending_pairing,
            reject_pending_pairing,
            list_paired_devices,
            list_paired_device_state,
            list_host_sources,
            set_source_grants,
            virtual_display_status,
            virtual_display_create,
            virtual_display_remove,
            virtual_display_resize,
            virtual_display_arrange,
            revoke_paired_device,
            revoke_all_devices,
            get_clipboard_share,
            set_clipboard_share,
            get_file_share,
            set_file_share,
            get_privacy_settings,
            get_experiments,
            set_experiments,
            set_privacy_curtain,
            add_share_files,
            list_share_queue,
            remove_share_file,
            viewer::update_language,
            get_streaming_badge,
            set_streaming_badge,
            get_wan_access,
            set_wan_access
        ]))
        .setup(move |app| {
            #[cfg(unix)]
            {
                let mut terminate = tauri::async_runtime::block_on(async {
                    tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
                })?;
                let handle = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    if terminate.recv().await.is_some() {
                        handle.exit(0);
                    }
                });
            }
            let Some(services) = services else {
                let profile =
                    state_profile::StateProfile::from_environment(dirs::data_dir().as_deref())?;
                app.manage(source_grants::lock_profile(
                    &profile
                        .file(".source-grants.lock")
                        .ok_or("Host state directory unavailable")?,
                )?);
                app.manage(Arc::new(settings::SharedSettings::load_or_default(
                    profile.file("settings.json"),
                )));
                tauri::async_runtime::block_on(viewer::open_hub(app.handle()))?;
                return Ok(());
            };
            #[cfg(target_os = "linux")]
            if let Some(window) = app.get_webview_window("main") {
                window.set_title("Leftcar")?;
            }
            services
                .server
                .set_clipboard(Arc::new(clipboard::TauriClipboard::new(
                    app.handle().clone(),
                )));
            let curtain_controller = make_curtain_controller(app.handle().clone());
            services.server.set_curtain_controller(curtain_controller);
            let panel_handles = std::sync::Arc::new(panel::PanelHandles {
                server: services.server.clone(),
                pairing: services.pairing.clone(),
                audit: services.audit.clone(),
                settings: services.settings.clone(),
                virtual_display: services.virtual_display.clone(),
                upnp: services.upnp.clone(),
                control_port: services.control_port,
                runtime: tauri::async_runtime::handle().inner().clone(),
            });
            app.manage(services.server);
            app.manage(services.pairing);
            app.manage(services.audit);
            app.manage(services.settings);
            app.manage(services.virtual_display.clone());
            tauri::async_runtime::spawn_blocking({
                let virtual_display = services.virtual_display.clone();
                move || virtual_display.recover_stale_if_due()
            });
            app.manage(services.upnp);
            app.manage(ControlEndpoint {
                port: services.control_port,
            });
            match panel::publish_default_panel(panel_handles) {
                Ok(port) => println!("panel on 127.0.0.1:{port}"),
                Err(error) => eprintln!("panel unavailable: {error}"),
            }
            warm_display_catalog(services.warmup_backend);
            create_indicator_window(app);

            let language = app.state::<Arc<settings::SharedSettings>>().language();
            let (show_label, pairing_label, quit_label, tray_tooltip) = match language {
                settings::HostLanguage::Ko => (
                    "화면 공유 관리",
                    "연결 코드 만들기…",
                    "Leftcar Host 종료",
                    "Leftcar Host — 백그라운드 실행 중",
                ),
                settings::HostLanguage::En => (
                    "Manage screen sharing",
                    "Generate Pairing Code…",
                    "Quit Leftcar Host",
                    "Leftcar Host — running in background",
                ),
            };

            let show_item = MenuItem::with_id(app, "show", show_label, true, None::<&str>)?;
            let pairing_item =
                MenuItem::with_id(app, "pairing", pairing_label, true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", quit_label, true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show_item, &pairing_item, &quit_item])?;
            #[cfg(target_os = "macos")]
            let icon = tauri::include_image!("icons/tray-template.png");
            #[cfg(not(target_os = "macos"))]
            let icon = app
                .default_window_icon()
                .cloned()
                .ok_or_else(|| "Leftcar Host tray icon is not configured".to_string())?;

            TrayIconBuilder::with_id("leftcar-host")
                .icon(icon)
                .icon_as_template(true)
                .menu(&menu)
                .tooltip(tray_tooltip)
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "show" => show_dashboard(app),
                    "pairing" => show_pairing_window(app),
                    "quit" => app.exit(0),
                    _ => {}
                })
                .build(app)?;

            // The dashboard window can lose its first-show race on slow
            // AppKit startups. Show+focus defensively; users reported the
            // app appearing to "not launch" when only the tray existed.
            show_dashboard(app.handle());

            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "main" {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    if window.hide().is_ok() {
                        set_dashboard_dock_visibility(
                            window.app_handle(),
                            DashboardPresentation::Hidden,
                        );
                    }
                }
            } else if window.label() == "pairing" {
                if let WindowEvent::CloseRequested { .. } = event {
                    // React teardown may not run when a native window closes.
                    // Burn only this window's offer, preserving a newer QR
                    // opened from the dashboard.
                    window
                        .app_handle()
                        .state::<Arc<pairing::PairingServer>>()
                        .cancel_view_offers(window.label());
                }
            }
        })
        .build(context)
        .expect("tauri build")
        .run(|app, event| {
            // Reopening an already-running macOS app does not run setup again.
            // Other windows (pairing/indicator) may be visible while main is
            // hidden, so restore main regardless of has_visible_windows.
            #[cfg(target_os = "macos")]
            if matches!(&event, tauri::RunEvent::Reopen { .. }) {
                show_dashboard(app);
            }
            if matches!(event, tauri::RunEvent::Exit)
                && app.try_state::<Arc<control::ControlServer>>().is_some()
            {
                bootstrap::run_exit_shutdown(
                    app.state::<Arc<upnp::UpnpMappingManager>>().inner().clone(),
                    app.state::<Arc<control::ControlServer>>().inner(),
                    app.state::<Arc<virtual_display::VirtualDisplayManager>>()
                        .inner(),
                    app.state::<Arc<audit::SessionAudit>>().inner(),
                    |future| {
                        tauri::async_runtime::block_on(future);
                    },
                );
            }
        });
}

/// Create the pairing window on first open; show+focus on later opens.
fn show_pairing_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("pairing") {
        let _ = window.show();
        let _ = window.set_focus();
        return;
    }
    let pairing_title = match app.state::<Arc<settings::SharedSettings>>().language() {
        settings::HostLanguage::Ko => "연결 코드 만들기",
        settings::HostLanguage::En => "Generate Pairing Code",
    };
    if let Err(e) = tauri::WebviewWindowBuilder::new(
        app,
        "pairing",
        WebviewUrl::App("index.html#/pairing".into()),
    )
    .title(pairing_title)
    .inner_size(420.0, 560.0)
    .resizable(false)
    .build()
    {
        eprintln!("failed to open pairing window: {e}");
    }
}

fn create_indicator_window(app: &tauri::App) {
    let mut builder = tauri::WebviewWindowBuilder::new(
        app,
        "indicator",
        WebviewUrl::App("index.html#/indicator".into()),
    )
    .title("leftcar-sharing-indicator")
    .decorations(false)
    .skip_taskbar(true)
    .always_on_top(true)
    .resizable(false)
    .inner_size(170.0, 30.0)
    .visible(false);
    #[cfg(target_os = "windows")]
    {
        builder = builder.content_protected(true);
    }

    if let Ok(Some(monitor)) = app.primary_monitor() {
        let scale = monitor.scale_factor();
        let margin = 12.0;
        let x = monitor.size().width as f64 / scale - 170.0 - margin;
        let y = margin;
        builder = builder.position(x, y);
    }

    if let Err(error) = builder.build() {
        eprintln!("failed to create indicator window: {error}");
        return;
    }
    if let Some(window) = app.get_webview_window("indicator") {
        // 배지가 클릭이나 포커스를 훔치지 않게 한다(가능한 버전에서만).
        // Wayland(tao)는 숨은 창의 GDK window가 아직 realize되지 않은 시점의
        // cursor-ignore 요청에서 패닉한다(tao event_loop.rs CursorIgnoreEvents
        // → window().unwrap()) — 리눅스에서는 배지가 클릭을 받는 대신 이
        // 요청을 건너뛴다(stick류 요청은 안전하다).
        if !cfg!(target_os = "linux") {
            let _ = window.set_ignore_cursor_events(true);
        }
        let _ = window.set_visible_on_all_workspaces(true);
    }
}

/// 프라이버시 커튼: 모니터마다 검은 풀스크린 오버레이를 띄운다(커튼 창은
/// macOS shim이 캡처에서 제외한다 — 제목 "leftcar-curtain"으로 식별).
/// 적용 성공 여부를 돌려준다 — 실패한 토글은 상태로 커밋되지 않아 다음
/// refresh 트리거에서 재시도된다(control.rs M3). WGC 모니터 캡처는 창
/// 제외를 지원하지 않아 Windows v1은 no-op이다.
#[cfg(target_os = "macos")]
fn make_curtain_controller(
    app_handle: tauri::AppHandle,
) -> std::sync::Arc<dyn Fn(bool) -> bool + Send + Sync> {
    std::sync::Arc::new(move |show| refresh_curtain_windows(&app_handle, show))
}

#[cfg(not(target_os = "macos"))]
fn make_curtain_controller(
    _app_handle: tauri::AppHandle,
) -> std::sync::Arc<dyn Fn(bool) -> bool + Send + Sync> {
    std::sync::Arc::new(|_show| {
        eprintln!("leftcar: privacy curtain is macOS-only in v1");
        true
    })
}

#[cfg(target_os = "macos")]
fn refresh_curtain_windows(app_handle: &tauri::AppHandle, show: bool) -> bool {
    let monitors = app_handle.available_monitors().unwrap_or_default();
    if monitors.is_empty() {
        return !show;
    }
    let mut applied = true;
    for (index, monitor) in monitors.iter().enumerate() {
        let label = format!("curtain-{index}");
        if !show {
            if let Some(window) = app_handle.get_webview_window(&label) {
                if window.close().is_err() {
                    applied = false;
                }
            }
            continue;
        }
        if app_handle.get_webview_window(&label).is_some() {
            continue;
        }
        let scale = monitor.scale_factor();
        let position = monitor.position();
        let size = monitor.size();
        let built = tauri::WebviewWindowBuilder::new(
            app_handle,
            &label,
            WebviewUrl::App("index.html#/curtain".into()),
        )
        .title("leftcar-curtain")
        .decorations(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .resizable(false)
        .maximizable(false)
        .position(position.x as f64 / scale, position.y as f64 / scale)
        .inner_size(size.width as f64 / scale, size.height as f64 / scale)
        .build();
        if let Err(error) = built {
            eprintln!("failed to create curtain window {index}: {error}");
            applied = false;
        }
    }
    applied
}

#[tauri::command]
fn get_status(
    state: tauri::State<'_, std::sync::Arc<control::ControlServer>>,
) -> control::StatusViewPublic {
    state.snapshot()
}

#[tauri::command]
fn get_host_platform(state: tauri::State<'_, std::sync::Arc<control::ControlServer>>) -> String {
    state.platform().into()
}

#[tauri::command]
fn get_control_port(state: tauri::State<'_, ControlEndpoint>) -> u16 {
    state.port
}

#[tauri::command]
fn get_lan_ip() -> Option<String> {
    local_lan_ip()
}

#[tauri::command]
fn get_km_status(
    device_id: String,
    state: tauri::State<'_, Arc<control::ControlServer>>,
) -> control_contract::km::KmStatus {
    state.km_status(&device_id)
}

#[tauri::command]
fn get_km_consent(
    device_id: String,
    state: tauri::State<'_, Arc<control::ControlServer>>,
) -> control_contract::km::KmViewerConsent {
    state.km_consent(&device_id)
}

#[tauri::command]
fn set_km_consent(
    device_id: String,
    mac_to_android: bool,
    android_to_mac: bool,
    state: tauri::State<'_, Arc<control::ControlServer>>,
) -> Result<control_contract::km::KmViewerConsent, String> {
    state.set_km_consent(
        &device_id,
        control_contract::km::KmViewerConsent {
            mac_to_android,
            android_to_mac,
        },
    )?;
    Ok(state.km_consent(&device_id))
}

#[tauri::command]
fn get_input_permission(
    state: tauri::State<'_, std::sync::Arc<control::ControlServer>>,
) -> Result<bool, String> {
    state.input_permission()
}

#[tauri::command]
fn request_input_permission(
    state: tauri::State<'_, std::sync::Arc<control::ControlServer>>,
) -> Result<bool, String> {
    state.request_input_permission()
}

#[tauri::command]
fn get_screen_permission(
    state: tauri::State<'_, std::sync::Arc<control::ControlServer>>,
) -> Result<bool, String> {
    state.screen_permission()
}

/// 뷰어 잠금 배너 탭으로 접수된 입력 허용 요청(60s TTL) — 대시보드 폴링용.
#[tauri::command]
fn list_input_requests(
    state: tauri::State<'_, std::sync::Arc<control::ControlServer>>,
) -> Vec<control::PendingInputRequestView> {
    state.pending_input_requests()
}

#[tauri::command]
fn open_system_settings(pane: Option<String>) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let url = match pane.as_deref() {
            Some("screen_capture") | Some("screencapture") => {
                "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture"
            }
            Some("inputMonitoring") => {
                "x-apple.systempreferences:com.apple.preference.security?Privacy_ListenEvent"
            }
            Some("remote_desktop") | Some("remotedesktop") => {
                "x-apple.systempreferences:com.apple.preference.security?Privacy_RemoteDesktop"
            }
            _ => "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility",
        };
        std::process::Command::new("open")
            .arg(url)
            .spawn()
            .map_err(|e| format!("failed to open macOS settings: {e}"))?;
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = pane;
        Ok(())
    }
}

#[tauri::command]
fn set_session_input(
    state: tauri::State<'_, std::sync::Arc<control::ControlServer>>,
    session: u32,
    enabled: bool,
) -> Result<(), String> {
    state.set_session_input(session, enabled)
}

#[tauri::command]
fn set_session_quality(
    state: tauri::State<'_, std::sync::Arc<control::ControlServer>>,
    session: u32,
    quality: Option<f32>,
) -> Result<(), String> {
    state.set_session_quality(session, quality)
}

#[tauri::command]
fn force_stop_session(
    state: tauri::State<'_, std::sync::Arc<control::ControlServer>>,
    session: u32,
) -> Result<(), String> {
    state.force_stop_session(session)
}

#[tauri::command]
fn begin_pairing(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, std::sync::Arc<pairing::PairingServer>>,
    endpoint: tauri::State<'_, ControlEndpoint>,
) -> Result<pairing::PairingSessionView, String> {
    let ip = local_lan_ip().ok_or("no LAN interface found")?;
    Ok(state.begin_pairing_for_view(
        &ip,
        endpoint.port,
        tailscale_ip().as_deref(),
        window.label(),
    ))
}

#[tauri::command]
fn cancel_pairing(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, std::sync::Arc<pairing::PairingServer>>,
    offer_id: String,
) -> bool {
    state.cancel_for_view(&offer_id, window.label())
}

#[tauri::command]
fn list_pending_pairings(
    state: tauri::State<'_, std::sync::Arc<pairing::PairingServer>>,
) -> Vec<pairing::PendingPairingView> {
    state.list_pending_views()
}

#[tauri::command]
fn approve_pending_pairing(
    server: tauri::State<'_, Arc<control::ControlServer>>,
    state: tauri::State<'_, std::sync::Arc<pairing::PairingServer>>,
    offer_id: String,
) -> Result<(), String> {
    let approved_device_id = state
        .approve_pending(&offer_id)
        .map_err(|e| e.to_string())?;
    let device = state
        .list_device_views()
        .into_iter()
        .find(|device| device.device_id == approved_device_id);
    let Some(device) = device else {
        return Ok(());
    };
    let needs_review_or_has_no_sources =
        device.source_grants.review_required || device.source_grants.source_ids.is_empty();
    if !needs_review_or_has_no_sources {
        return Ok(());
    }
    let displays = server.backend().list_displays().unwrap_or_default();
    let display_ids: Vec<String> = displays.into_iter().filter_map(|d| d.source_id).collect();
    if !display_ids.is_empty() {
        let _ = server.set_source_grants_for_credential(
            &device.device_id,
            display_ids,
            Some(&device.source_grants.credential_id),
        );
    }
    Ok(())
}

#[tauri::command]
fn reject_pending_pairing(
    state: tauri::State<'_, std::sync::Arc<pairing::PairingServer>>,
    offer_id: String,
) -> Result<(), String> {
    state.reject_pending(&offer_id).map_err(|e| e.to_string())
}

#[tauri::command]
fn list_host_sources(
    server: tauri::State<'_, Arc<control::ControlServer>>,
) -> Result<Vec<control_contract::host::DisplayInfo>, String> {
    server.host_sources()
}
#[tauri::command]
fn set_source_grants(
    server: tauri::State<'_, Arc<control::ControlServer>>,
    device_id: String,
    source_ids: Vec<String>,
    credential_id: String,
) -> Result<source_grants::GrantView, String> {
    server.set_source_grants_for_credential(&device_id, source_ids, Some(&credential_id))
}

/// 확장 디스플레이 상태. UI 폴링용 — 프로브 결과, 라이브 정보, 최근 뷰어
/// 메트릭에서 도출한 기본 모드 제안을 함께 돌려준다.
#[tauri::command]
async fn virtual_display_status(
    server: tauri::State<'_, Arc<control::ControlServer>>,
    manager: tauri::State<'_, Arc<virtual_display::VirtualDisplayManager>>,
) -> Result<virtual_display::VirtualDisplayStatusPublic, String> {
    let server = server.inner().clone();
    let manager = manager.inner().clone();
    tauri::async_runtime::spawn_blocking(move || build_virtual_display_status(&server, &manager))
        .await
        .map_err(|e| e.to_string())
}

fn build_virtual_display_status(
    server: &Arc<control::ControlServer>,
    manager: &Arc<virtual_display::VirtualDisplayManager>,
) -> virtual_display::VirtualDisplayStatusPublic {
    server.poll_virtual_display_idle_release();
    manager.recover_stale_if_due();
    manager.public_status(server.latest_viewer_metrics().map(|metrics| {
        virtual_display::ViewerDisplayMetrics {
            physical_width: metrics.physical_width,
            physical_height: metrics.physical_height,
            density_dpi: metrics.density_dpi,
        }
    }))
}

#[tauri::command]
async fn virtual_display_arrange(
    server: tauri::State<'_, Arc<control::ControlServer>>,
    manager: tauri::State<'_, Arc<virtual_display::VirtualDisplayManager>>,
    position: virtual_display::DisplayPosition,
) -> Result<(), String> {
    let _change = server.begin_virtual_display_change()?;
    let manager = manager.inner().clone();
    tauri::async_runtime::spawn_blocking(move || manager.arrange(position))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn virtual_display_resize(
    server: tauri::State<'_, Arc<control::ControlServer>>,
    width: u32,
    height: u32,
    scale: u32,
) -> Result<virtual_display::LiveVirtualDisplayPublic, String> {
    server
        .resize_virtual_display(virtual_display::DisplayMode {
            width,
            height,
            scale,
        })
        .await
}

/// 확장 디스플레이 생성. 이미 화면 승인된 기기에 새 소스만 추가한다.
/// 권한 추가는 기존 스트림을 유지하며 미검토·거부 기기는 변경하지 않는다.
#[tauri::command]
async fn virtual_display_create(
    server: tauri::State<'_, Arc<control::ControlServer>>,
    pairing: tauri::State<'_, std::sync::Arc<pairing::PairingServer>>,
    audit: tauri::State<'_, std::sync::Arc<audit::SessionAudit>>,
    manager: tauri::State<'_, Arc<virtual_display::VirtualDisplayManager>>,
    width: u32,
    height: u32,
    scale: u32,
) -> Result<virtual_display::VirtualDisplayStatusPublic, String> {
    let _change = server.begin_virtual_display_change()?;
    let manager = manager.inner().clone();
    let worker = manager.clone();
    let live = tauri::async_runtime::spawn_blocking(move || worker.create(width, height, scale))
        .await
        .map_err(|e| e.to_string())??;
    let Some(source_id) = live.source_id.clone() else {
        return Err("virtual display has no stable source id".into());
    };
    audit.log(
        "virtual_display_created",
        serde_json::json!({
            "sourceId": source_id,
            "displayId": live.display_id,
            "logicalWidth": live.logical_width,
            "logicalHeight": live.logical_height,
            "scale": live.scale,
            "modeVerified": live.mode_verified,
        }),
    );
    for device in pairing.list_device_views() {
        let Some(ids) = grants_with_virtual_source(
            &device.source_grants.source_ids,
            device.source_grants.review_required,
            &source_id,
        ) else {
            continue;
        };
        let _ = server.set_source_grants_for_credential(
            &device.device_id,
            ids,
            Some(&device.source_grants.credential_id),
        );
    }
    Ok(build_virtual_display_status(&server, &manager))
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
        assert!(grants_with_virtual_source(&[], false, "v").is_none());
    }
}

/// 확장 디스플레이 제거. 시스템 반영은 비동기(~30s)라 상태가 제거 중으로
/// 잠깐 표시될 수 있다.
#[tauri::command]
async fn virtual_display_remove(
    server: tauri::State<'_, Arc<control::ControlServer>>,
    audit: tauri::State<'_, std::sync::Arc<audit::SessionAudit>>,
    manager: tauri::State<'_, Arc<virtual_display::VirtualDisplayManager>>,
) -> Result<virtual_display::VirtualDisplayStatusPublic, String> {
    let _change = server.begin_virtual_display_change()?;
    let manager = manager.inner().clone();
    let worker = manager.clone();
    let _vanished = tauri::async_runtime::spawn_blocking(move || worker.remove())
        .await
        .map_err(|e| e.to_string())??;
    audit.log("virtual_display_removed", serde_json::json!({}));
    Ok(build_virtual_display_status(&server, &manager))
}

#[tauri::command]
fn list_paired_devices(
    state: tauri::State<'_, std::sync::Arc<pairing::PairingServer>>,
) -> Vec<pairing::PairedDeviceView> {
    state.list_device_views()
}

#[tauri::command]
fn list_paired_device_state(
    server: tauri::State<'_, Arc<control::ControlServer>>,
    state: tauri::State<'_, Arc<pairing::PairingServer>>,
) -> pairing::PairedDeviceState {
    let mut state = state.list_device_state();
    let connected: std::collections::HashSet<String> =
        server.connected_device_ids().into_iter().collect();
    for device in state.devices.iter_mut() {
        device.connected = connected.contains(&device.device_id);
    }
    state
}

#[tauri::command]
fn revoke_paired_device(
    server: tauri::State<'_, Arc<control::ControlServer>>,
    device_id: String,
) -> pairing::RevokeOutcome {
    server.revoke_device(&device_id)
}
#[tauri::command]
fn revoke_all_devices(
    server: tauri::State<'_, Arc<control::ControlServer>>,
) -> pairing::RevokeOutcome {
    server.revoke_all_devices()
}

#[tauri::command]
fn get_clipboard_share(state: tauri::State<'_, std::sync::Arc<control::ControlServer>>) -> bool {
    state.clipboard_share_enabled()
}

#[tauri::command]
fn set_clipboard_share(
    state: tauri::State<'_, std::sync::Arc<control::ControlServer>>,
    settings: tauri::State<'_, std::sync::Arc<settings::SharedSettings>>,
    enabled: bool,
) -> Result<bool, String> {
    settings.set_clipboard_share(enabled)?;
    state.set_clipboard_share(enabled);
    Ok(enabled)
}

#[tauri::command]
fn get_file_share(settings: tauri::State<'_, std::sync::Arc<settings::SharedSettings>>) -> bool {
    settings.file_share()
}

#[tauri::command]
fn get_streaming_badge(
    settings: tauri::State<'_, std::sync::Arc<settings::SharedSettings>>,
) -> bool {
    settings.streaming_badge()
}

#[tauri::command]
fn get_wan_access(settings: tauri::State<'_, std::sync::Arc<settings::SharedSettings>>) -> bool {
    settings.wan_access()
}

#[tauri::command]
fn set_wan_access(
    endpoint: tauri::State<'_, ControlEndpoint>,
    settings: tauri::State<'_, std::sync::Arc<settings::SharedSettings>>,
    upnp: tauri::State<'_, std::sync::Arc<upnp::UpnpMappingManager>>,
    audit_state: tauri::State<'_, std::sync::Arc<audit::SessionAudit>>,
    enabled: bool,
) -> Result<bool, String> {
    settings.set_wan_access(enabled)?;
    audit_state.log(
        "wan_access_changed",
        serde_json::json!({ "enabled": enabled }),
    );
    if enabled {
        let upnp = upnp.inner().clone();
        let port = endpoint.port;
        if let Some(local_ip) = local_lan_ip() {
            tauri::async_runtime::spawn(upnp.enable(port, local_ip));
        } else {
            eprintln!("UPnP: local LAN IP not found");
            tauri::async_runtime::spawn(upnp.disable());
        }
    } else {
        let upnp = upnp.inner().clone();
        tauri::async_runtime::spawn(upnp.disable());
    }
    Ok(enabled)
}

#[tauri::command]
fn set_streaming_badge(
    settings: tauri::State<'_, std::sync::Arc<settings::SharedSettings>>,
    enabled: bool,
) -> Result<bool, String> {
    settings.set_streaming_badge(enabled)?;
    Ok(enabled)
}

#[tauri::command]
fn get_experiments(
    settings: tauri::State<'_, std::sync::Arc<settings::SharedSettings>>,
) -> settings::ExperimentSettings {
    settings.experiment()
}

#[tauri::command]
fn set_experiments(
    settings: tauri::State<'_, std::sync::Arc<settings::SharedSettings>>,
    experiment: settings::ExperimentSettings,
) -> Result<settings::ExperimentSettings, String> {
    settings.set_experiment(experiment)?;
    for (key, value) in settings::experiment_env_vars(&settings.experiment()) {
        std::env::set_var(key, value);
    }
    Ok(settings.experiment())
}

#[tauri::command]
fn get_privacy_settings(
    settings: tauri::State<'_, std::sync::Arc<settings::SharedSettings>>,
) -> bool {
    settings.privacy_curtain()
}

#[tauri::command]
async fn set_privacy_curtain(
    state: tauri::State<'_, std::sync::Arc<control::ControlServer>>,
    settings: tauri::State<'_, std::sync::Arc<settings::SharedSettings>>,
    audit_state: tauri::State<'_, std::sync::Arc<audit::SessionAudit>>,
    enabled: bool,
) -> Result<(), String> {
    settings.set_privacy_curtain(enabled)?;
    state.refresh_curtain();
    if enabled {
        // 이미 스트리밍 중인 세션의 SCK 필터는 시작 시점의 창 스냅샷으로
        // 제외 목록을 만들었다 — 방금 띄운 커튼이 캡처에서 빠지게 같은
        // 형태로 재시작해 필터를 다시 만든다(H1).
        state.restart_sessions_for_curtain().await;
    }
    audit_state.log(
        "privacy_curtain_changed",
        serde_json::json!({ "enabled": enabled }),
    );
    Ok(())
}

#[tauri::command]
fn set_file_share(
    settings: tauri::State<'_, std::sync::Arc<settings::SharedSettings>>,
    audit_state: tauri::State<'_, std::sync::Arc<audit::SessionAudit>>,
    enabled: bool,
) -> Result<(), String> {
    settings.set_file_share(enabled)?;
    audit_state.log(
        "file_share_changed",
        serde_json::json!({ "enabled": enabled }),
    );
    Ok(())
}

/// 파일 공유 대기열에 파일을 올린다. 다이얼로그 취소는 no-op(빈 목록)이다.
/// rfd의 동기 패널은 메인 스레드에서 호출하면 막히므로 블로킹 스레드에서
/// 띄운다(Tauri 명령은 기본적으로 메인 스레드에서 실행된다).
#[tauri::command]
async fn add_share_files(
    server: tauri::State<'_, std::sync::Arc<control::ControlServer>>,
    settings: tauri::State<'_, std::sync::Arc<settings::SharedSettings>>,
) -> Result<file_transfer::AddShareFilesResult, String> {
    let server = server.inner().clone();
    let dialog_title = match settings.language() {
        settings::HostLanguage::Ko => "Leftcar — 파일 공유",
        settings::HostLanguage::En => "Leftcar — File Sharing",
    };
    let picked = tauri::async_runtime::spawn_blocking(move || {
        rfd::FileDialog::new()
            .set_title(dialog_title)
            .pick_files()
            .unwrap_or_default()
    })
    .await
    .map_err(|error| format!("file dialog failed: {error:?}"))?;
    Ok(server.file_transfer_state().add_share_files(picked))
}

#[tauri::command]
fn list_share_queue(
    server: tauri::State<'_, std::sync::Arc<control::ControlServer>>,
) -> Vec<file_transfer::ShareQueueEntry> {
    server.file_transfer_state().queue_entries()
}

#[tauri::command]
fn remove_share_file(
    server: tauri::State<'_, std::sync::Arc<control::ControlServer>>,
    queue_id: String,
) -> bool {
    server.file_transfer_state().remove_share_file(&queue_id)
}

/// 웹뷰의 언어 토글(leftcar_lang)을 네이티브 표면(트레이 메뉴·파일 대화상자)
/// 와 공유하기 위해 settings.json에 남긴다. 다음 기동 때 트레이가 이 값을 읽는다.
#[tauri::command]
fn set_language(
    settings: tauri::State<'_, std::sync::Arc<settings::SharedSettings>>,
    language: String,
) -> Result<(), String> {
    let parsed = match language.as_str() {
        "ko" => settings::HostLanguage::Ko,
        "en" => settings::HostLanguage::En,
        other => return Err(format!("unsupported language: {other}")),
    };
    settings.set_language(parsed)
}

#[cfg(test)]
mod tests {
    #[cfg(target_os = "macos")]
    use super::activation_policy_for_dashboard;
    use super::{dock_visibility_for_dashboard, DashboardPresentation};

    #[cfg(target_os = "macos")]
    #[test]
    fn hidden_dashboard_uses_accessory_activation_policy() {
        assert!(matches!(
            activation_policy_for_dashboard(DashboardPresentation::Hidden),
            tauri::ActivationPolicy::Accessory
        ));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn visible_dashboard_uses_regular_activation_policy() {
        assert!(matches!(
            activation_policy_for_dashboard(DashboardPresentation::Visible),
            tauri::ActivationPolicy::Regular
        ));
    }

    #[test]
    fn hidden_dashboard_removes_the_macos_dock_icon() {
        assert!(!dock_visibility_for_dashboard(
            DashboardPresentation::Hidden
        ));
    }

    #[test]
    fn visible_dashboard_restores_the_macos_dock_icon() {
        assert!(dock_visibility_for_dashboard(
            DashboardPresentation::Visible
        ));
    }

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

#[cfg(test)]
mod dev_server_guard_tests {
    use super::{dev_server_reachable_on_any, loopback_candidates, probe_dev_server_with_retries};

    #[test]
    fn passes_when_only_ipv6_loopback_listens() {
        let listener = match std::net::TcpListener::bind(("::1", 0)) {
            Ok(listener) => listener,
            Err(error) => panic!("IPv6 loopback bind unavailable in this environment: {error}"),
        };
        let port = listener.local_addr().unwrap().port();
        assert!(
            dev_server_reachable_on_any(&loopback_candidates(port)),
            "vite가 [::1]로만 리슨해도 가드는 통과해야 한다"
        );
    }

    #[test]
    fn passes_when_only_ipv4_loopback_listens() {
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        assert!(
            dev_server_reachable_on_any(&loopback_candidates(port)),
            "vite가 127.0.0.1로만 리슨해도 가드는 통과해야 한다"
        );
    }

    #[test]
    fn fails_when_no_loopback_candidate_listens() {
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        drop(listener);
        assert!(
            !dev_server_reachable_on_any(&loopback_candidates(addr.port())),
            "양쪽 loopback 모두 닫혀 있으면 가드는 실패해야 한다 — 빈 window 원인 상태"
        );
    }

    #[test]
    fn loopback_candidates_cover_both_ip_versions() {
        let candidates = loopback_candidates(1420);
        assert!(candidates
            .iter()
            .any(|addr| addr.ip() == std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST)));
        assert!(candidates
            .iter()
            .any(|addr| addr.ip() == std::net::IpAddr::V6(std::net::Ipv6Addr::LOCALHOST)));
    }

    #[test]
    fn detects_open_and_closed_dev_ports() {
        let open = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        assert!(
            probe_dev_server_with_retries(open.local_addr().unwrap()),
            "열린 포트는 도달 가능"
        );

        let closed = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let closed_addr = closed.local_addr().unwrap();
        drop(closed);
        assert!(
            !probe_dev_server_with_retries(closed_addr),
            "닫힌 포트는 도달 불가 — 빈 window 원인 상태"
        );
    }
}
