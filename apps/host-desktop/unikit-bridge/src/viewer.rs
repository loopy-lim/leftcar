#[cfg(all(target_os = "linux", not(test)))]
use std::ffi::CString;
use std::fs;
use std::path::PathBuf;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicU64, Ordering},
};
use std::time::{Duration, Instant};
use unikit_bridge::prelude::*;
use viewer_app_core::pairing;
use viewer_desktop::{
    DecodedFrame, DesktopViewer, DesktopViewerHandle, EngineError, EngineOptions, EnginePorts,
    HostTarget, InputEvent, PairingState, SourceSelector, ViewerCommand, ViewerEvent,
};
use yuv::{YuvPlanarImage, YuvRange, YuvStandardMatrix, yuv420_to_rgba};

pub const DEFAULT_VIEWER_SURFACE: &str = "leftcar-viewer";
const MAX_FRAME_EDGE: u32 = 8192;
const MAX_FRAME_PIXELS: u64 = 16_777_216;

#[cfg(all(target_os = "linux", not(test)))]
unsafe extern "C" {
    fn unikit_surface_publish_rgba(
        name: *const std::ffi::c_char,
        width: u32,
        height: u32,
        rgba: *const u8,
        len: usize,
    ) -> bool;
    fn unikit_surface_remove(name: *const std::ffi::c_char);
}

#[cfg(any(not(target_os = "linux"), test))]
fn publish_surface_rgba(name: &str, width: u32, height: u32, rgba: &[u8]) -> bool {
    !name.is_empty()
        && width > 0
        && height > 0
        && rgba.len() == (width as usize) * (height as usize) * 4
}

#[cfg(all(target_os = "linux", not(test)))]
fn publish_surface_rgba(name: &str, width: u32, height: u32, rgba: &[u8]) -> bool {
    let Ok(c_name) = CString::new(name) else {
        return false;
    };
    unsafe {
        unikit_surface_publish_rgba(c_name.as_ptr(), width, height, rgba.as_ptr(), rgba.len())
    }
}

#[cfg(any(not(target_os = "linux"), test))]
fn remove_surface(_name: &str) {}

#[cfg(all(target_os = "linux", not(test)))]
fn remove_surface(name: &str) {
    if let Ok(c_name) = CString::new(name) {
        unsafe { unikit_surface_remove(c_name.as_ptr()) };
    }
}

pub fn decode_i420_to_rgba(frame: &DecodedFrame) -> std::result::Result<Vec<u8>, String> {
    let (width, height) = (frame.width, frame.height);
    if !(1..=MAX_FRAME_EDGE).contains(&width)
        || !(1..=MAX_FRAME_EDGE).contains(&height)
        || u64::from(width) * u64::from(height) > MAX_FRAME_PIXELS
    {
        return Err("Invalid picture dimensions".to_string());
    }
    let mut rgba = vec![0u8; (width as usize) * (height as usize) * 4];
    yuv420_to_rgba(
        &YuvPlanarImage {
            width,
            height,
            y_plane: &frame.y,
            y_stride: frame
                .y_stride
                .try_into()
                .map_err(|_| "Invalid Y stride".to_string())?,
            u_plane: &frame.u,
            u_stride: frame
                .u_stride
                .try_into()
                .map_err(|_| "Invalid U stride".to_string())?,
            v_plane: &frame.v,
            v_stride: frame
                .v_stride
                .try_into()
                .map_err(|_| "Invalid V stride".to_string())?,
        },
        &mut rgba,
        width * 4,
        YuvRange::Limited,
        YuvStandardMatrix::Bt709,
    )
    .map_err(|error| error.to_string())?;
    Ok(rgba)
}

fn env_absolute_path(key: &str) -> Option<PathBuf> {
    std::env::var_os(key)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
}

fn viewer_engine_dir() -> Result<PathBuf> {
    let dir = env_absolute_path("LEFTCAR_VIEWER_DATA_DIR")
        .or_else(|| env_absolute_path("UNIKIT_ENGINE_APP_DATA").map(|d| d.join("viewer-state")))
        .or_else(|| env_absolute_path("XDG_DATA_HOME").map(|d| d.join("leftcar-host/viewer-state")))
        .ok_or_else(|| {
            UnikitError::internal("Missing UNIKIT_ENGINE_APP_DATA for desktop viewer engine")
        })?;
    fs::create_dir_all(&dir).map_err(|error| {
        UnikitError::internal(format!("Cannot create viewer state directory: {error}"))
    })?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&dir, fs::Permissions::from_mode(0o700));
    }
    Ok(dir)
}

fn open_viewer_ports(device_name: Option<&str>) -> Result<EnginePorts> {
    let dir = viewer_engine_dir()?;
    let mut ports = EnginePorts::open(dir)
        .map_err(|error| UnikitError::internal(format!("Cannot open viewer store: {error}")))?;
    if let Some(name) = device_name.map(str::trim).filter(|name| !name.is_empty()) {
        ports.core.device_name = name.to_string();
    }
    Ok(ports)
}

#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ViewerPairSnapshot {
    pub status: String,
    pub host: String,
    pub port: u16,
    pub detail: String,
}

#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ViewerStreamSnapshot {
    pub active: bool,
    pub host: String,
    pub port: u16,
    pub surface_name: String,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub frames_rendered: u64,
    pub input_enabled: bool,
    pub rtt_ms: Option<u64>,
    pub error: Option<String>,
    pub command_error: Option<String>,
    pub terminated_reason: Option<String>,
}

impl ViewerStreamSnapshot {
    fn note_frame(
        &mut self,
        width: u32,
        height: u32,
        outcome: std::result::Result<bool, String>,
    ) -> bool {
        match outcome {
            Ok(true) => {
                self.width = width;
                self.height = height;
                self.frames_rendered += 1;
                self.error = None;
                true
            }
            Ok(false) => false,
            Err(error) => {
                self.error = Some(error);
                false
            }
        }
    }

    fn restart(&mut self, width: u32, height: u32, fps: u32) {
        self.width = width;
        self.height = height;
        self.fps = fps;
        self.error = None;
        self.command_error = None;
    }

    fn note_input_status(&mut self, enabled: bool) {
        self.input_enabled = enabled;
        self.command_error = None;
    }

    fn resubmit_command(&mut self) {
        self.command_error = None;
    }

    fn reject_command(&mut self, error: &EngineError) -> bool {
        let fatal = matches!(error, EngineError::Unauthorized);
        self.command_error = Some(error.to_string());
        if fatal {
            self.active = false;
        }
        fatal
    }
}

struct ActiveStream {
    generation: u64,
    handle: Arc<DesktopViewerHandle>,
    surface_name: String,
    stop_flag: Arc<AtomicBool>,
    state: Arc<Mutex<ViewerStreamSnapshot>>,
}

static PAIR_GENERATION: AtomicU64 = AtomicU64::new(0);
static ACTIVE_PAIR: Mutex<Option<Arc<DesktopViewerHandle>>> = Mutex::new(None);
static PAIR_STATE: Mutex<Option<ViewerPairSnapshot>> = Mutex::new(None);

static STREAM_GENERATION: AtomicU64 = AtomicU64::new(0);
static ACTIVE_STREAM: Mutex<Option<ActiveStream>> = Mutex::new(None);

pub fn discover_nearby() -> Result<serde_json::Value> {
    let found = viewer_discovery::nearby()
        .map_err(|error| UnikitError::internal(format!("Discovery failed: {error}")))?;
    let computers: Vec<_> = found
        .into_iter()
        .map(|computer| {
            serde_json::json!({
                "name": computer.name,
                "host": computer.host,
                "port": computer.port,
            })
        })
        .collect();
    Ok(serde_json::Value::Array(computers))
}

fn set_pair_state(generation: u64, next: ViewerPairSnapshot) {
    if PAIR_GENERATION.load(Ordering::Acquire) != generation {
        return;
    }
    if let Ok(mut guard) = PAIR_STATE.lock() {
        *guard = Some(next);
    }
}

pub fn pair_state() -> ViewerPairSnapshot {
    PAIR_STATE
        .lock()
        .ok()
        .and_then(|guard| guard.clone())
        .unwrap_or_else(|| ViewerPairSnapshot {
            status: "idle".to_string(),
            host: String::new(),
            port: 0,
            detail: String::new(),
        })
}

pub fn cancel_active_pair() -> bool {
    let generation = PAIR_GENERATION.fetch_add(1, Ordering::AcqRel) + 1;
    let existing = ACTIVE_PAIR.lock().ok().and_then(|mut slot| slot.take());
    if let Some(handle) = existing {
        set_pair_state(
            generation,
            ViewerPairSnapshot {
                status: "cancelled".to_string(),
                host: String::new(),
                port: 0,
                detail: String::new(),
            },
        );
        let _ = handle.send(ViewerCommand::Disconnect);
        let _ = handle.send(ViewerCommand::Shutdown);
        true
    } else {
        false
    }
}

pub fn start_pair_with_code(
    host: &str,
    port: u16,
    code: &str,
    device_name: &str,
) -> Result<ViewerPairSnapshot> {
    let clean_code: String = code.chars().filter(|ch| ch.is_ascii_digit()).collect();
    if !pairing::can_submit_pairing_code(&clean_code, true, false) {
        return Err(UnikitError::invalid_args("Pairing code must be 6 digits"));
    }
    cancel_active_pair();
    let generation = PAIR_GENERATION.fetch_add(1, Ordering::AcqRel) + 1;
    let label = if device_name.trim().is_empty() {
        "Leftcar Desktop"
    } else {
        device_name.trim()
    };
    let ports = open_viewer_ports(Some(label))?;
    let host_owned = host.to_string();
    let target = HostTarget {
        host: host_owned.clone(),
        port,
    };
    let handle = Arc::new(DesktopViewer::start(
        EngineOptions {
            target,
            decoder: None,
        },
        ports,
    ));
    handle
        .send(ViewerCommand::PairByCode {
            code: clean_code,
            device_name: label.to_string(),
        })
        .map_err(|error| UnikitError::internal(error.to_string()))?;

    let initial = ViewerPairSnapshot {
        status: "pending".to_string(),
        host: host_owned.clone(),
        port,
        detail: String::new(),
    };
    if let Ok(mut slot) = ACTIVE_PAIR.lock() {
        *slot = Some(Arc::clone(&handle));
    }
    set_pair_state(generation, initial.clone());

    let worker_handle = Arc::clone(&handle);
    std::thread::Builder::new()
        .name("leftcar-viewer-pair".into())
        .spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(45);
            let mut outcome = ViewerPairSnapshot {
                status: "timeout".to_string(),
                host: host_owned.clone(),
                port,
                detail: "Pairing timed out".to_string(),
            };
            while Instant::now() < deadline && PAIR_GENERATION.load(Ordering::Acquire) == generation
            {
                match worker_handle
                    .events
                    .recv_timeout(Duration::from_millis(250))
                {
                    Ok(ViewerEvent::Pairing(PairingState::Paired(paired_target))) => {
                        outcome = ViewerPairSnapshot {
                            status: "paired".to_string(),
                            host: paired_target.host,
                            port: paired_target.port,
                            detail: String::new(),
                        };
                        break;
                    }
                    Ok(ViewerEvent::Pairing(PairingState::Rejected)) => {
                        outcome = ViewerPairSnapshot {
                            status: "rejected".to_string(),
                            host: host_owned.clone(),
                            port,
                            detail: "Pairing request was rejected by the host".to_string(),
                        };
                        break;
                    }
                    Ok(ViewerEvent::Error(error)) => {
                        outcome = ViewerPairSnapshot {
                            status: "error".to_string(),
                            host: host_owned.clone(),
                            port,
                            detail: error.to_string(),
                        };
                        break;
                    }
                    Ok(ViewerEvent::Terminated { reason }) => {
                        outcome = ViewerPairSnapshot {
                            status: "error".to_string(),
                            host: host_owned.clone(),
                            port,
                            detail: reason,
                        };
                        break;
                    }
                    Ok(_) => {}
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                }
            }
            set_pair_state(generation, outcome);
            let _ = worker_handle.send(ViewerCommand::Disconnect);
            let _ = worker_handle.send(ViewerCommand::Shutdown);
            if let Ok(mut slot) = ACTIVE_PAIR.lock()
                && slot
                    .as_ref()
                    .is_some_and(|current| Arc::ptr_eq(current, &worker_handle))
            {
                *slot = None;
            }
        })
        .map_err(|error| UnikitError::internal(format!("Cannot spawn pairing worker: {error}")))?;

    Ok(initial)
}

pub fn fetch_catalog(host: &str, port: u16) -> Result<serde_json::Value> {
    let ports = open_viewer_ports(None)?;
    let handle = DesktopViewer::start(
        EngineOptions {
            target: HostTarget {
                host: host.to_string(),
                port,
            },
            decoder: None,
        },
        ports,
    );
    handle
        .send(ViewerCommand::Connect)
        .map_err(|error| UnikitError::internal(error.to_string()))?;

    let deadline = Instant::now() + Duration::from_secs(8);
    let mut response = serde_json::json!({
        "status": "error",
        "unauthorized": false,
        "error": "Timed out connecting to remote host",
        "displays": [],
    });
    while Instant::now() < deadline {
        match handle.events.recv_timeout(Duration::from_millis(200)) {
            Ok(ViewerEvent::Catalog(catalog)) => {
                let displays: Vec<_> = catalog
                    .displays
                    .into_iter()
                    .map(|display| {
                        serde_json::json!({
                            "sourceId": display.source_id,
                            "index": display.index,
                            "name": display.name,
                            "width": display.width,
                            "height": display.height,
                        })
                    })
                    .collect();
                response = serde_json::json!({
                    "status": "ok",
                    "unauthorized": false,
                    "error": "",
                    "displays": displays,
                });
                break;
            }
            Ok(ViewerEvent::Error(EngineError::Unauthorized)) => {
                response = serde_json::json!({
                    "status": "unauthorized",
                    "unauthorized": true,
                    "error": "Pairing required",
                    "displays": [],
                });
                break;
            }
            Ok(ViewerEvent::Error(error)) => {
                response = serde_json::json!({
                    "status": "error",
                    "unauthorized": false,
                    "error": error.to_string(),
                    "displays": [],
                });
                break;
            }
            Ok(ViewerEvent::Terminated { reason }) => {
                response = serde_json::json!({
                    "status": "error",
                    "unauthorized": false,
                    "error": reason,
                    "displays": [],
                });
                break;
            }
            Ok(_) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    let _ = handle.send(ViewerCommand::Disconnect);
    let _ = handle.send(ViewerCommand::Shutdown);
    Ok(response)
}

pub fn close_stream() {
    STREAM_GENERATION.fetch_add(1, Ordering::AcqRel);
    let existing = ACTIVE_STREAM.lock().ok().and_then(|mut slot| slot.take());
    if let Some(active) = existing {
        active.stop_flag.store(true, Ordering::Release);
        let _ = active.handle.send(ViewerCommand::StopStream);
        let _ = active.handle.send(ViewerCommand::Disconnect);
        let _ = active.handle.send(ViewerCommand::Shutdown);
        remove_surface(&active.surface_name);
        if let Ok(mut guard) = active.state.lock() {
            guard.active = false;
        }
    }
}

pub struct OpenStreamSpec {
    pub host: String,
    pub port: u16,
    pub source_id: Option<String>,
    pub source_index: u32,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub surface_name: Option<String>,
}

pub fn open_stream(spec: OpenStreamSpec) -> Result<ViewerStreamSnapshot> {
    close_stream();
    let generation = STREAM_GENERATION.fetch_add(1, Ordering::AcqRel) + 1;
    let surface = spec
        .surface_name
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_VIEWER_SURFACE.to_string());
    let ports = open_viewer_ports(None)?;
    let handle = Arc::new(DesktopViewer::start(
        EngineOptions {
            target: HostTarget {
                host: spec.host.clone(),
                port: spec.port,
            },
            decoder: None,
        },
        ports,
    ));
    let selector = match spec.source_id.filter(|id| !id.trim().is_empty()) {
        Some(id) => SourceSelector::Id(id),
        None => SourceSelector::Index(spec.source_index),
    };
    let req_w = spec.width.clamp(320, 4096);
    let req_h = spec.height.clamp(240, 2160);
    let req_fps = spec.fps.clamp(15, 120);
    handle
        .send(ViewerCommand::Connect)
        .map_err(|error| UnikitError::internal(error.to_string()))?;
    handle
        .send(ViewerCommand::StartStream {
            source: selector,
            width: req_w,
            height: req_h,
            fps: req_fps,
        })
        .map_err(|error| UnikitError::internal(error.to_string()))?;

    let initial = ViewerStreamSnapshot {
        active: true,
        host: spec.host,
        port: spec.port,
        surface_name: surface.clone(),
        width: req_w,
        height: req_h,
        fps: req_fps,
        frames_rendered: 0,
        input_enabled: false,
        rtt_ms: None,
        error: None,
        command_error: None,
        terminated_reason: None,
    };
    let state = Arc::new(Mutex::new(initial.clone()));
    let stop_flag = Arc::new(AtomicBool::new(false));

    let pump_handle = Arc::clone(&handle);
    let pump_state = Arc::clone(&state);
    let pump_stop = Arc::clone(&stop_flag);
    let pump_surface = surface.clone();
    std::thread::Builder::new()
        .name("leftcar-viewer-surface".into())
        .spawn(move || {
            let is_current = || {
                !pump_stop.load(Ordering::Acquire)
                    && STREAM_GENERATION.load(Ordering::Acquire) == generation
            };
            while is_current() {
                match pump_handle.events.recv_timeout(Duration::from_millis(200)) {
                    Ok(ViewerEvent::Frame(frame)) => {
                        let outcome = decode_i420_to_rgba(&frame).map(|rgba| {
                            is_current()
                                && publish_surface_rgba(
                                    &pump_surface,
                                    frame.width,
                                    frame.height,
                                    &rgba,
                                )
                        });
                        let presented = pump_state
                            .lock()
                            .map(|mut guard| guard.note_frame(frame.width, frame.height, outcome))
                            .unwrap_or(false);
                        if presented {
                            let _ = pump_handle.send(ViewerCommand::FramePresented);
                        }
                    }
                    Ok(ViewerEvent::StreamStarted {
                        width, height, fps, ..
                    })
                    | Ok(ViewerEvent::Reconfigured {
                        width, height, fps, ..
                    }) => {
                        if let Ok(mut guard) = pump_state.lock() {
                            guard.restart(width, height, fps);
                        }
                    }
                    Ok(ViewerEvent::Stats(stats)) => {
                        if let Ok(mut guard) = pump_state.lock() {
                            guard.rtt_ms = stats.rtt_ms;
                        }
                    }
                    Ok(ViewerEvent::InputStatus { enabled }) => {
                        if let Ok(mut guard) = pump_state.lock() {
                            guard.note_input_status(enabled);
                        }
                    }
                    Ok(ViewerEvent::Terminated { reason }) => {
                        if let Ok(mut guard) = pump_state.lock() {
                            guard.active = false;
                            guard.terminated_reason = Some(reason);
                        }
                        break;
                    }
                    Ok(ViewerEvent::Error(error)) => {
                        let fatal = pump_state
                            .lock()
                            .map(|mut guard| guard.reject_command(&error))
                            .unwrap_or(true);
                        if fatal {
                            break;
                        }
                    }
                    Ok(_) => {}
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                        if let Ok(mut guard) = pump_state.lock() {
                            guard.active = false;
                        }
                        break;
                    }
                }
            }
            if STREAM_GENERATION.load(Ordering::Acquire) == generation {
                remove_surface(&pump_surface);
            }
        })
        .map_err(|error| UnikitError::internal(format!("Cannot spawn viewer pump: {error}")))?;

    if let Ok(mut slot) = ACTIVE_STREAM.lock() {
        *slot = Some(ActiveStream {
            generation,
            handle,
            surface_name: surface,
            stop_flag,
            state,
        });
    }
    Ok(initial)
}

pub fn stream_state() -> ViewerStreamSnapshot {
    let Ok(guard) = ACTIVE_STREAM.lock() else {
        return ViewerStreamSnapshot::default();
    };
    let Some(active) = guard.as_ref() else {
        return ViewerStreamSnapshot::default();
    };
    if active.generation != STREAM_GENERATION.load(Ordering::Acquire) {
        return ViewerStreamSnapshot::default();
    }
    active.state.lock().map(|s| s.clone()).unwrap_or_default()
}

pub fn set_stream_control(enabled: bool) -> Result<()> {
    let (handle, state) = ACTIVE_STREAM
        .lock()
        .ok()
        .and_then(|guard| {
            guard
                .as_ref()
                .map(|active| (Arc::clone(&active.handle), Arc::clone(&active.state)))
        })
        .ok_or_else(|| UnikitError::internal("No active viewer stream"))?;
    let command = if enabled {
        ViewerCommand::RequestControl
    } else {
        ViewerCommand::ReleaseControl
    };
    handle
        .send(command)
        .map_err(|error| UnikitError::internal(error.to_string()))?;
    if let Ok(mut guard) = state.lock() {
        guard.resubmit_command();
    }
    Ok(())
}

pub fn send_stream_input(event: InputEvent) -> Result<()> {
    let handle = ACTIVE_STREAM
        .lock()
        .ok()
        .and_then(|guard| guard.as_ref().map(|active| Arc::clone(&active.handle)))
        .ok_or_else(|| UnikitError::internal("No active viewer stream"))?;
    handle
        .send(ViewerCommand::SendInput(event))
        .map_err(|error| UnikitError::internal(error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_i420_frame_to_opaque_rgba_and_publishes_to_surface() {
        let frame = DecodedFrame {
            generation: 1,
            width: 2,
            height: 2,
            y: vec![16, 16, 0, 235, 235, 0],
            y_stride: 3,
            u: vec![128],
            u_stride: 1,
            v: vec![128],
            v_stride: 1,
            pts_us: 0,
        };
        let rgba = decode_i420_to_rgba(&frame).unwrap();
        assert_eq!(rgba.len(), 16);
        assert_eq!(&rgba[0..8], &[0, 0, 0, 255, 0, 0, 0, 255]);
        assert_eq!(&rgba[8..16], &[255; 8]);
        assert!(publish_surface_rgba(DEFAULT_VIEWER_SURFACE, 2, 2, &rgba));
    }

    fn live_stream() -> ViewerStreamSnapshot {
        ViewerStreamSnapshot {
            active: true,
            ..ViewerStreamSnapshot::default()
        }
    }

    #[test]
    fn presented_frame_clears_an_earlier_decode_failure() {
        let mut state = live_stream();
        assert!(!state.note_frame(1920, 1080, Err("Invalid picture dimensions".into())));
        assert_eq!(state.error.as_deref(), Some("Invalid picture dimensions"));
        assert!(!state.note_frame(1920, 1080, Ok(false)));
        assert_eq!(state.frames_rendered, 0);
        assert_eq!(state.error.as_deref(), Some("Invalid picture dimensions"));
        assert!(state.note_frame(1920, 1080, Ok(true)));
        assert!(state.error.is_none());
        assert_eq!(state.frames_rendered, 1);
        assert!(state.active);
    }

    #[test]
    fn rejected_command_outlives_frames_until_input_status_or_restart() {
        let mut state = live_stream();
        assert!(!state.reject_command(&EngineError::State("control connection closed".into())));
        assert!(state.active);
        assert!(state.note_frame(1920, 1080, Ok(true)));
        assert!(state.error.is_none());
        assert_eq!(
            state.command_error.as_deref(),
            Some("control connection closed")
        );
        state.note_input_status(false);
        assert!(state.command_error.is_none());
        assert!(!state.reject_command(&EngineError::State("requestInputEnable rejected".into())));
        state.resubmit_command();
        assert!(state.command_error.is_none());
        assert!(!state.reject_command(&EngineError::State("requestInputEnable rejected".into())));
        state.restart(1280, 720, 30);
        assert!(state.command_error.is_none());
        assert_eq!((state.width, state.height, state.fps), (1280, 720, 30));
    }

    #[test]
    fn unauthorized_engine_error_stops_the_stream() {
        let mut state = live_stream();
        assert!(state.reject_command(&EngineError::Unauthorized));
        assert!(!state.active);
        assert_eq!(
            state.command_error.as_deref(),
            Some("unauthorized: 다시 페어링해 주세요.")
        );
    }

    #[test]
    fn snapshot_publishes_command_errors_as_command_error() {
        let mut state = live_stream();
        state.reject_command(&EngineError::Unauthorized);
        let json = serde_json::to_string(&state).unwrap();
        assert!(json.contains("\"commandError\":\"unauthorized: 다시 페어링해 주세요.\""));
    }

    #[test]
    fn rejects_oversized_frame_dimensions() {
        let frame = DecodedFrame {
            generation: 1,
            width: 9000,
            height: 9000,
            y: vec![],
            y_stride: 9000,
            u: vec![],
            u_stride: 4500,
            v: vec![],
            v_stride: 4500,
            pts_us: 0,
        };
        assert!(decode_i420_to_rgba(&frame).is_err());
    }
}
