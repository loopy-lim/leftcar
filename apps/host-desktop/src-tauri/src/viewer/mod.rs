pub(crate) mod canvas;
mod decoder;
pub(crate) mod hub;
pub(crate) mod input;
mod layout;
#[cfg(target_os = "linux")]
mod native;
mod storage;
#[cfg(not(target_os = "linux"))]
mod native {
    use super::*;
    pub fn install(_: &WebviewWindow, _: Arc<Stream>) -> Result<(), String> {
        Ok(())
    }
    pub fn update(_: &WebviewWindow, _: Option<bool>) -> Result<(), String> {
        Ok(())
    }
    pub fn visible(_: String, _: bool) {}
    pub fn redraw(_: String) {}
    pub fn remove(_: &str) {}
}
mod shutdown;
mod stream;
#[cfg(target_os = "linux")]
mod video;
use crate::settings::{HostLanguage, SharedSettings, ViewScale};
use layout::{Dock, Layout};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
};
use stream::Stream;
use tauri::{ipc::Channel, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use viewer_desktop::{
    DesktopViewer, DesktopViewerHandle, EngineOptions, EnginePorts, HostTarget, ViewerCommand,
    ViewerUdpPorts,
};

const HUB: &str = "viewer-hub";
#[derive(Clone, Deserialize, Serialize)]
pub struct Computer {
    pub name: String,
    pub host: String,
    pub port: u16,
}
impl Computer {
    fn target(&self) -> HostTarget {
        HostTarget {
            host: self.host.clone(),
            port: self.port,
        }
    }
    fn name_key(&self) -> String {
        format!("desktop.computerName.{}:{}", self.host, self.port)
    }
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Display {
    pub source_id: Option<String>,
    pub index: u32,
    pub name: String,
    pub width: u32,
    pub height: u32,
}
fn msg(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn dir() -> Result<PathBuf, String> {
    static DIR: std::sync::OnceLock<Result<PathBuf, String>> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        let data = dirs::data_dir();
        let profile = crate::state_profile::StateProfile::from_environment(data.as_deref())?;
        storage::prepare(&profile, data.as_deref())
    })
    .clone()
}
fn ports() -> Result<EnginePorts, String> {
    EnginePorts::open(dir()?).map_err(msg)
}
async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(msg)?
}
fn stop(h: Arc<DesktopViewerHandle>) {
    std::thread::spawn(move || {
        let _ = h.send(ViewerCommand::Disconnect);
        let _ = h.send(ViewerCommand::Shutdown);
    });
}
#[derive(Default)]
struct ViewerEvents(Mutex<Option<Channel<Value>>>);

impl ViewerEvents {
    fn subscribe(&self, channel: Channel<Value>) {
        *self.0.lock().unwrap() = Some(channel);
    }

    fn send(&self, event: Value) {
        if let Some(channel) = self.0.lock().unwrap().as_ref() {
            let _ = channel.send(event);
        }
    }
}
#[derive(Clone)]
enum Session {
    Hub(Arc<hub::Hub>),
    Stream(Arc<Stream>),
    Closed,
}
impl Session {
    fn events(&self) -> Option<&ViewerEvents> {
        match self {
            Self::Hub(h) => Some(&h.events),
            Self::Stream(s) => Some(&s.events),
            Self::Closed => None,
        }
    }

    fn stop(self) {
        match self {
            Self::Hub(h) => {
                h.close();
            }
            Self::Stream(s) => s.close(),
            Self::Closed => {}
        }
    }
}
#[derive(Default)]
struct ViewerState {
    sessions: Mutex<BTreeMap<String, Session>>,
    next: AtomicU64,
    engines: Arc<shutdown::Engines>,
    exiting: std::sync::atomic::AtomicBool,
    opening: tokio::sync::Mutex<()>,
}
fn lookup<T: Clone>(sessions: &Mutex<BTreeMap<String, T>>, label: &str) -> Result<T, String> {
    sessions
        .lock()
        .unwrap()
        .get(label)
        .cloned()
        .ok_or_else(|| "unknown viewer window".into())
}
fn session(w: &WebviewWindow) -> Result<Session, String> {
    lookup(&w.state::<ViewerState>().sessions, w.label())
}
fn hub(w: &WebviewWindow) -> Result<Arc<hub::Hub>, String> {
    match session(w)? {
        Session::Hub(h) => Ok(h),
        _ => Err("expected viewer hub".into()),
    }
}
fn stream(w: &WebviewWindow) -> Result<Arc<Stream>, String> {
    match session(w)? {
        Session::Stream(s) => Ok(s),
        _ => Err("expected viewer stream".into()),
    }
}
fn retire(app: &tauri::AppHandle, label: &str) {
    let old = app
        .state::<ViewerState>()
        .sessions
        .lock()
        .unwrap()
        .remove(label);
    if let Some(s) = old {
        s.stop();
        native::remove(label);
    }
}
fn caller_allowed(label: &str, command: &str) -> bool {
    let contract = matches!(command, "unikit_contract_hash" | "unikit_dispatch");
    match label {
        "main" => true,
        "indicator" => matches!(command, "get_status" | "get_streaming_badge"),
        "pairing" => {
            contract
                || matches!(
                    command,
                    "get_lan_ip"
                        | "get_control_port"
                        | "list_paired_device_state"
                        | "begin_pairing"
                        | "cancel_pairing"
                        | "list_pending_pairings"
                        | "approve_pending_pairing"
                        | "reject_pending_pairing"
                        | "revoke_paired_device"
                        | "revoke_all_devices"
                        | "list_host_sources"
                        | "set_source_grants"
                        | "get_km_consent"
                        | "set_km_consent"
                        | "get_km_status"
                        | "open_system_settings"
                )
        }
        HUB => contract || command.starts_with("viewer_"),
        _ => label.starts_with("viewer-stream-") && command.starts_with("viewer_"),
    }
}
#[tauri::command]
pub fn unikit_contract_hash() -> Result<String, String> {
    Ok(control_contract::host_package()
        .generate_typescript()
        .map_err(msg)?
        .contract_hash)
}
#[tauri::command]
pub fn unikit_dispatch(command: String, args: Value) -> Result<Value, String> {
    if !matches!(
        command.as_str(),
        "normalizePairingCode" | "checkDiscoveredHost"
    ) {
        return Err("Unsupported desktop control command".into());
    }
    control_contract::host_package()
        .invoke_json(&command, args)
        .map_err(msg)
}
pub fn guard(handler: impl Fn(tauri::ipc::Invoke) -> bool) -> impl Fn(tauri::ipc::Invoke) -> bool {
    move |invoke| {
        if caller_allowed(
            invoke.message.webview_ref().label(),
            invoke.message.command(),
        ) {
            handler(invoke)
        } else {
            invoke
                .resolver
                .reject("Command unavailable from this window");
            true
        }
    }
}
fn native_title(language: HostLanguage, names: Option<(&str, &str)>) -> String {
    let viewer = match language {
        HostLanguage::Ko => "Leftcar 뷰어",
        HostLanguage::En => "Leftcar Viewer",
    };
    names.map_or_else(
        || viewer.into(),
        |(computer, display)| format!("{computer} · {display} — {viewer}"),
    )
}
pub fn plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri::plugin::Builder::new("desktop-viewer")
        .setup(|app, _| {
            if let Err(e) = dir() {
                eprintln!("Leftcar viewer state unavailable: {e}");
            }
            app.manage(ViewerState::default());
            Ok(())
        })
        .on_event(|app, event| match event {
            tauri::RunEvent::WindowEvent {
                label,
                event: tauri::WindowEvent::Destroyed,
                ..
            } => retire(app, label),
            tauri::RunEvent::WindowEvent {
                label,
                event: tauri::WindowEvent::Focused(false),
                ..
            } => {
                let s = app
                    .state::<ViewerState>()
                    .sessions
                    .lock()
                    .unwrap()
                    .get(label)
                    .cloned();
                if let Some(Session::Stream(s)) = s {
                    s.capture(false);
                }
            }
            tauri::RunEvent::ExitRequested { code, api, .. } => {
                let state = app.state::<ViewerState>();
                if !state.exiting.swap(true, Ordering::AcqRel) {
                    let sessions = std::mem::take(&mut *state.sessions.lock().unwrap());
                    for (_, s) in sessions {
                        s.stop();
                    }
                    let engines = state.engines.clone();
                    if engines.active() {
                        api.prevent_exit();
                        let app = app.clone();
                        let code = code.unwrap_or(0);
                        std::thread::spawn(move || {
                            engines.wait(std::time::Duration::from_secs(3));
                            app.exit(code);
                        });
                    }
                }
            }
            _ => {}
        })
        .build()
}
fn url(app: &impl Manager<tauri::Wry>, mode: &str) -> WebviewUrl {
    let lang = app.state::<Arc<SharedSettings>>().language().as_str();
    WebviewUrl::App(format!("viewer.html?window={mode}&lang={lang}").into())
}
fn settings_event(app: &tauri::AppHandle) -> Value {
    let s = app.state::<Arc<SharedSettings>>().get();
    json!({"kind":"settings","lang":s.language.as_str(),"view":{"scale":s.view_scale,"diagnostics":s.view_diagnostics}})
}
fn settings_changed(app: &tauri::AppHandle) {
    let settings = app.state::<Arc<SharedSettings>>().get();
    let sessions = app.state::<ViewerState>().sessions.lock().unwrap().clone();
    let event = settings_event(app);
    for (label, session) in sessions {
        let Some(w) = app.get_webview_window(&label) else {
            continue;
        };
        let names = match &session {
            Session::Stream(s) => Some((s.computer.name.as_str(), s.display.name.as_str())),
            Session::Hub(_) => None,
            Session::Closed => continue,
        };
        let _ = w.set_title(&native_title(settings.language, names));
        if let Session::Stream(s) = &session {
            s.layout
                .lock()
                .unwrap()
                .defaults(settings.view_scale, settings.view_diagnostics);
            let _ = native::update(&w, None);
        }
        if let Some(events) = session.events() {
            events.send(event.clone());
        }
    }
}
#[tauri::command(rename = "set_language")]
pub fn update_language(
    app: tauri::AppHandle,
    settings: tauri::State<'_, Arc<SharedSettings>>,
    language: String,
) -> Result<(), String> {
    crate::set_language(settings, language)?;
    settings_changed(&app);
    Ok(())
}
#[tauri::command(rename = "set_view_settings")]
pub fn update_view_settings(
    app: tauri::AppHandle,
    settings: tauri::State<'_, Arc<SharedSettings>>,
    diagnostics_default: Option<bool>,
    scale: Option<ViewScale>,
    udp_ports: Option<ViewerUdpPorts>,
) -> Result<crate::settings::ViewSettings, String> {
    let value = settings.set_view_settings(diagnostics_default, scale, udp_ports)?;
    settings_changed(&app);
    Ok(value)
}
#[tauri::command]
pub fn viewer_udp_ports(window: WebviewWindow) -> Result<ViewerUdpPorts, String> {
    hub(&window)?;
    Ok(window.state::<Arc<SharedSettings>>().get().view_udp_ports)
}
#[tauri::command]
pub fn viewer_set_udp_ports(
    window: WebviewWindow,
    udp_ports: ViewerUdpPorts,
) -> Result<ViewerUdpPorts, String> {
    hub(&window)?;
    window
        .state::<Arc<SharedSettings>>()
        .set_view_settings(None, None, Some(udp_ports))
        .map(|s| s.udp_ports)
}
fn focus(w: &WebviewWindow) -> Result<(), String> {
    w.show()
        .and_then(|_| w.unminimize())
        .and_then(|_| w.set_focus())
        .map_err(msg)
}
#[tauri::command]
pub async fn viewer_open_hub(window: WebviewWindow) -> Result<(), String> {
    if window.label() != "main" {
        session(&window)?;
    }
    open_hub(window.app_handle()).await
}
pub(crate) async fn open_hub(app: &tauri::AppHandle) -> Result<(), String> {
    let state = app.state::<ViewerState>();
    let _guard = state.opening.lock().await;
    if let Some(w) = app.get_webview_window(HUB) {
        return focus(&w);
    }
    let h = Session::Hub(Arc::default());
    state.sessions.lock().unwrap().insert(HUB.into(), h);
    match WebviewWindowBuilder::new(app, HUB, url(app, "hub"))
        .inner_size(960., 640.)
        .min_inner_size(420., 480.)
        .title(native_title(
            app.state::<Arc<SharedSettings>>().language(),
            None,
        ))
        .build()
    {
        Ok(_) => Ok(()),
        Err(e) => {
            state.sessions.lock().unwrap().remove(HUB);
            Err(msg(e))
        }
    }
}
#[tauri::command]
pub async fn viewer_open_display(
    window: WebviewWindow,
    computer: Computer,
    display: Display,
    fps: u32,
) -> Result<(), String> {
    let caller = session(&window)?;
    let state = window.state::<ViewerState>();
    let _guard = state.opening.lock().await;
    let key = Layout::key(&computer, &display);
    match caller {
        Session::Stream(s) if s.key == key => return s.retry(),
        Session::Hub(_) => {}
        _ => return Err("invalid stream target".into()),
    }
    let previous = state
        .sessions
        .lock()
        .unwrap()
        .values()
        .find_map(|s| match s {
            Session::Stream(s) if s.key == key => Some(s.clone()),
            _ => None,
        });
    if let Some(s) = previous {
        if let Some(w) = window.get_webview_window(&s.label) {
            s.retry()?;
            return focus(&w);
        }
    }
    if display.width < 2 || display.height < 2 {
        return Err("invalid display dimensions".into());
    }
    let settings = window.state::<Arc<SharedSettings>>().get();
    let layout = layout::load(
        &dir()?,
        &key,
        Layout::new(fps, settings.view_scale, settings.view_diagnostics),
    )?;
    let label = format!(
        "viewer-stream-{}",
        state.next.fetch_add(1, Ordering::Relaxed) + 1
    );
    let (s, rx) = Stream::new(
        window.app_handle().clone(),
        label.clone(),
        computer,
        display,
        layout,
        settings.view_udp_ports,
    )?;
    let monitors = if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        Vec::new()
    } else {
        window
            .available_monitors()
            .map_err(msg)?
            .into_iter()
            .map(Into::into)
            .collect()
    };
    let ([w, h], position) = layout.geometry(
        &monitors,
        window.current_monitor().map_err(msg)?.map(Into::into),
    );
    let mut builder =
        WebviewWindowBuilder::new(window.app_handle(), &label, url(&window, "stream"))
            .title(native_title(
                settings.language,
                Some((&s.computer.name, &s.display.name)),
            ))
            .inner_size(w, h)
            .min_inner_size(480., 320.);
    if let Some([x, y]) = position {
        builder = builder.position(x, y);
    }
    state
        .sessions
        .lock()
        .unwrap()
        .insert(label.clone(), Session::Stream(s.clone()));
    let result = (|| {
        let w = builder.build().map_err(msg)?;
        if let (Ok(size), Ok(scale)) = (w.inner_size(), w.scale_factor()) {
            let height = size
                .height
                .saturating_sub((f64::from(layout.height) * scale) as u32);
            if size.width >= 16 && height >= 16 {
                s.allocated([size.width, height], 0);
            }
        }
        if let Err(e) = native::install(&w, s.clone()).and_then(|_| s.launch(rx)) {
            let _ = w.close();
            return Err(e);
        }
        Ok(())
    })();
    if result.is_err() {
        state.sessions.lock().unwrap().remove(&label);
        s.close();
    }
    result
}
fn preferences(l: Layout) -> Value {
    json!({"computer":null,"display":null,"stream":null,"dock":l.dock,"collapsed":l.collapsed,"scaleMode":l.scale_mode,"maxFps":l.max_fps,"diagnostics":l.diagnostics,"overrides":{"scale":l.scale_override,"diagnostics":l.diagnostics_override.is_some()},"fullscreen":false,"alwaysOnTop":false})
}
#[tauri::command]
pub fn viewer_subscribe(window: WebviewWindow, on_event: Channel<Value>) -> Result<(), String> {
    let session = session(&window)?;
    let events = session.events().ok_or("viewer window is closed")?;
    events.subscribe(on_event);
    events.send(settings_event(window.app_handle()));
    Ok(())
}

#[tauri::command]
pub fn viewer_window_state(window: WebviewWindow) -> Result<Value, String> {
    match session(&window)? {
        Session::Stream(s) => Ok(s.snapshot()),
        Session::Hub(_) => {
            let settings = window.state::<Arc<SharedSettings>>().get();
            Ok(preferences(Layout::new(
                60,
                settings.view_scale,
                settings.view_diagnostics,
            )))
        }
        Session::Closed => Err("stream closed".into()),
    }
}
#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Control {
    Request,
    Release,
}
#[tauri::command]
pub fn viewer_control(window: WebviewWindow, action: Control) -> Result<(), String> {
    stream(&window)?.control(matches!(action, Control::Request))
}
#[tauri::command]
pub fn viewer_set_capture(window: WebviewWindow, active: bool) -> Result<(), String> {
    let s = stream(&window)?;
    s.capture(active && window.is_focused().map_err(msg)?);
    Ok(())
}
#[tauri::command]
pub fn viewer_set_bar(
    window: WebviewWindow,
    dock: Dock,
    height: i32,
    collapsed: Option<bool>,
    diagnostics: Option<bool>,
) -> Result<(), String> {
    if !(12..=8192).contains(&height) {
        return Err("invalid bar height".into());
    }
    stream(&window)?.edit_layout(|l| {
        l.dock = dock;
        l.height = height;
        l.collapsed = collapsed.unwrap_or(height <= 12);
        if let Some(d) = diagnostics {
            l.diagnostics = d;
            l.diagnostics_override = Some(d);
        }
    })?;
    native::update(&window, None)
}
#[tauri::command]
pub fn viewer_set_video_visible(window: WebviewWindow, visible: bool) -> Result<(), String> {
    let s = stream(&window)?;
    if !visible {
        s.capture(false);
    }
    native::update(&window, Some(visible))
}
#[tauri::command]
pub fn viewer_set_policy(
    window: WebviewWindow,
    max_fps: u32,
    scale_mode: ViewScale,
) -> Result<(), String> {
    stream(&window)?.edit_layout(|l| {
        l.max_fps = max_fps.clamp(1, 90);
        l.scale_mode = scale_mode;
        l.scale_override = true;
    })?;
    native::update(&window, None)
}
#[tauri::command]
pub fn viewer_fullscreen(window: WebviewWindow, on: bool) -> Result<(), String> {
    stream(&window)?;
    window.set_fullscreen(on).map_err(msg)
}
#[tauri::command]
pub fn viewer_always_on_top(window: WebviewWindow, on: bool) -> Result<(), String> {
    stream(&window)?;
    window.set_always_on_top(on).map_err(msg)
}
#[tauri::command]
pub fn viewer_close_display(window: WebviewWindow) -> Result<(), String> {
    let s = stream(&window)?;
    window
        .state::<ViewerState>()
        .sessions
        .lock()
        .unwrap()
        .insert(window.label().into(), Session::Closed);
    s.close();
    let label = s.label.clone();
    window
        .run_on_main_thread(move || native::remove(&label))
        .map_err(msg)
}
#[tauri::command]
pub fn viewer_close_window(window: WebviewWindow) -> Result<(), String> {
    session(&window)?;
    window.close().map_err(msg)
}
