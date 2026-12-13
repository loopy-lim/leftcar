//! Wayland glue for the Linux Host: output enumeration, screen capture via
//! wlr-screencopy, and remote input injection via wlr virtual pointer /
//! keyboard. Each area owns its own compositor connection; multiple
//! connections from one process are ordinary Wayland clients (grim, wtype).
//!
//! Everything here fails with descriptive strings; the backend turns them
//! into session errors or startup errors (lib.rs fatal path).

use std::collections::HashMap;
use std::os::fd::{AsFd as _, AsRawFd as _, FromRawFd as _, OwnedFd};
use std::time::{Duration, Instant};

use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::{wl_buffer, wl_output, wl_registry, wl_seat, wl_shm, wl_shm_pool};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, WEnum};
use wayland_protocols_wlr::screencopy::v1::client::zwlr_screencopy_frame_v1::ZwlrScreencopyFrameV1;
use wayland_protocols_wlr::screencopy::v1::client::zwlr_screencopy_manager_v1::ZwlrScreencopyManagerV1;
use wayland_protocols_wlr::virtual_pointer::v1::client::zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1;
use wayland_protocols_wlr::virtual_pointer::v1::client::zwlr_virtual_pointer_v1::{
    self, ZwlrVirtualPointerV1,
};

// zwlr_virtual_keyboard is not in wayland-protocols yet; generate bindings
// from the vendored upstream XML (wlroots MIT license, see protocols/).
pub mod virtual_keyboard {
    use wayland_client;
    use wayland_client::protocol::*;

    #[doc(hidden)]
    pub mod __interfaces {
        use wayland_client::protocol::__interfaces::*;
        wayland_scanner::generate_interfaces!("./protocols/wlr-virtual-keyboard-unstable-v1.xml");
    }
    use self::__interfaces::*;

    wayland_scanner::generate_client_code!("./protocols/wlr-virtual-keyboard-unstable-v1.xml");
}
use virtual_keyboard::zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1;
use virtual_keyboard::zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1;

/// What the current compositor advertises. Missing screencopy is fatal for
/// the backend; missing virtual input degrades to input-off.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct GlobalAvailability {
    pub outputs: usize,
    pub seats: usize,
    pub screencopy: bool,
    pub virtual_pointer: bool,
    pub virtual_keyboard: bool,
}

impl GlobalAvailability {
    pub(crate) fn supports_capture(&self) -> bool {
        self.outputs > 0 && self.screencopy
    }

    pub(crate) fn supports_input(&self) -> bool {
        self.seats > 0 && self.virtual_pointer && self.virtual_keyboard
    }
}

/// Probe the current compositor once: what can this host do?
pub(crate) fn probe_globals() -> Result<GlobalAvailability, String> {
    let conn = Connection::connect_to_env().map_err(|e| format!("Wayland connect: {e}"))?;
    let (globals, mut queue) =
        registry_queue_init::<RegistryOnly>(&conn).map_err(|e| format!("Wayland registry: {e}"))?;
    let mut state = RegistryOnly;
    queue.roundtrip(&mut state).map_err(|e| e.to_string())?;
    let mut availability = GlobalAvailability::default();
    globals.contents().with_list(|list| {
        for global in list {
            match global.interface.as_str() {
                "wl_output" => availability.outputs += 1,
                "wl_seat" => availability.seats += 1,
                "zwlr_screencopy_manager_v1" => availability.screencopy = true,
                "zwlr_virtual_pointer_manager_v1" => availability.virtual_pointer = true,
                "zwp_virtual_keyboard_manager_v1" => availability.virtual_keyboard = true,
                _ => {}
            }
        }
    });
    Ok(availability)
}

struct RegistryOnly;

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for RegistryOnly {
    fn event(
        _state: &mut Self,
        _registry: &wl_registry::WlRegistry,
        _event: wl_registry::Event,
        _data: &GlobalListContents,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

// ---------------------------------------------------------------------------
// Output enumeration
// ---------------------------------------------------------------------------

/// One Wayland output, in compositor-global coordinates (wl_output geometry).
#[derive(Debug, Clone)]
pub(crate) struct OutputInfo {
    /// wl_output v4 name, e.g. "HDMI-A-3"; the source_id grant key derives
    /// from it. Without v4 the name is a non-stable placeholder.
    pub name: String,
    /// Whether `name` came from the wl_output v4 name event (stable across
    /// sessions and therefore grantable).
    pub stable_name: bool,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// Scan outputs with a short-lived connection. Stable names need wl_output
/// v4 (Hyprland ships v4; older compositors get the "output" placeholder and
/// their outputs stay ungrantable, mirroring the Windows mirrored-monitor
/// rule).
pub(crate) fn list_outputs() -> Result<Vec<OutputInfo>, String> {
    let conn = Connection::connect_to_env().map_err(|e| format!("Wayland connect: {e}"))?;
    let mut queue = conn.new_event_queue::<ScanState>();
    // A registry of our own: GlobalList only binds the first instance of a
    // multi-instance global such as wl_output, so each announced output is bound by name.
    let _registry = conn
        .display()
        .get_registry::<(), ScanState>(&queue.handle(), ());
    let mut state = ScanState::default();
    // Three roundtrips: announcements (which queue the binds), bind delivery, then
    // geometry/mode/name + Done.
    for _ in 0..3 {
        queue.roundtrip(&mut state).map_err(|e| e.to_string())?;
    }

    let mut infos: Vec<OutputInfo> = state
        .outputs
        .values()
        .filter_map(|output| output.done.as_ref())
        .map(|scan| OutputInfo {
            name: scan.name.clone().unwrap_or_else(|| "output".into()),
            stable_name: scan.name.is_some(),
            x: scan.x,
            y: scan.y,
            width: scan.width,
            height: scan.height,
        })
        .collect();
    if infos.is_empty() {
        return Err("no Wayland outputs are advertised".into());
    }
    infos.sort_by_key(|info| (info.x, info.y));
    Ok(infos)
}

#[derive(Default, Clone)]
struct OutputScan {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    name: Option<String>,
}

#[derive(Default)]
struct ScanState {
    outputs: HashMap<u32, BoundOutput>,
}

struct BoundOutput {
    proxy: wl_output::WlOutput,
    pending: OutputScan,
    done: Option<OutputScan>,
}

impl Dispatch<wl_registry::WlRegistry, ()> for ScanState {
    fn event(
        state: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _data: &(),
        _conn: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        state.registry_event(registry, event, qh);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "needs a private two-output headless sway and LEFTCAR_TEST_SWAYSOCK"]
    fn disabling_target_removes_it_from_catalog_and_stops_its_copier() {
        let socket = std::env::var("LEFTCAR_TEST_SWAYSOCK").expect("private headless sway socket");
        assert_eq!(std::env::var("SWAYSOCK").as_deref(), Ok(socket.as_str()));
        let outputs = list_outputs().unwrap();
        assert_eq!(outputs.len(), 2);
        assert!(outputs.iter().all(|o| o.name.starts_with("HEADLESS-")));
        let target = &outputs[1].name;
        let mut copier = ScreenCopier::new(target).unwrap();
        let toggle = |action| {
            std::process::Command::new("swaymsg")
                .args(["-s", &socket, "output", target, action])
                .status()
                .unwrap()
                .success()
        };
        assert!(toggle("disable"));
        let remaining = list_outputs();
        let captured = copier.capture().err();
        let resolved = copier.resolve_target(target);
        assert!(toggle("enable"));
        let remaining = remaining.unwrap();
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].name, outputs[0].name);
        assert_eq!(captured.as_deref(), Some("capture output removed"));
        assert!(resolved.is_err());
    }

    #[test]
    #[ignore = "needs a Wayland compositor; run with WAYLAND_DISPLAY set"]
    fn every_announced_output_is_listed_once() {
        let conn = Connection::connect_to_env().expect("wayland connection");
        let (globals, _queue) =
            registry_queue_init::<crate::linux_backend::wayland::RegistryOnly>(&conn)
                .expect("registry");
        let announced = globals.contents().with_list(|list| {
            list.iter()
                .filter(|global| global.interface == "wl_output")
                .count()
        });
        let outputs = list_outputs().expect("outputs");
        assert_eq!(outputs.len(), announced, "{outputs:?}");
        let mut names: Vec<&str> = outputs.iter().map(|o| o.name.as_str()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), outputs.len(), "duplicate outputs: {outputs:?}");
    }
}

/// `wl_output` is a multi-instance global, so it is bound by its own registry
/// name as the registry announces it; `GlobalList::bind` only ever returns the
/// first output, which would list one monitor once per monitor.
impl ScanState {
    fn registry_event<State: Dispatch<wl_output::WlOutput, u32> + 'static>(
        &mut self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        qh: &QueueHandle<State>,
    ) {
        match event {
            wl_registry::Event::Global {
                name,
                interface,
                version,
            } if interface == "wl_output" => {
                let version = version.min(wl_output::WlOutput::interface().version);
                self.outputs.insert(
                    name,
                    BoundOutput {
                        proxy: registry.bind(name, version, qh, name),
                        pending: OutputScan::default(),
                        done: None,
                    },
                );
            }
            wl_registry::Event::GlobalRemove { name } => {
                if let Some(output) = self.outputs.remove(&name) {
                    if output.proxy.version() >= 3 {
                        output.proxy.release();
                    }
                }
            }
            _ => {}
        }
    }

    fn update(&mut self, name: u32, event: wl_output::Event) {
        if let Some(output) = self.outputs.get_mut(&name) {
            if let wl_output::Event::Done = event {
                output.done = Some(output.pending.clone());
            } else {
                output_event(&mut output.pending, event);
            }
        }
    }
}

fn output_event(scan: &mut OutputScan, event: wl_output::Event) {
    match event {
        wl_output::Event::Geometry { x, y, .. } => {
            scan.x = x;
            scan.y = y;
        }
        wl_output::Event::Mode {
            flags,
            width,
            height,
            ..
        } => match flags {
            WEnum::Value(flags) if flags.contains(wl_output::Mode::Current) => {
                scan.width = width;
                scan.height = height;
            }
            _ => {}
        },
        wl_output::Event::Name { name } => scan.name = Some(name),
        _ => {}
    }
}

impl Dispatch<wl_output::WlOutput, u32> for ScanState {
    fn event(
        state: &mut Self,
        _output: &wl_output::WlOutput,
        event: wl_output::Event,
        name: &u32,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        state.update(*name, event);
    }
}

// ---------------------------------------------------------------------------
// Screen capture (wlr-screencopy)
// ---------------------------------------------------------------------------

/// A captured output frame in BGRA byte order.
pub(crate) struct CapturedFrame {
    pub bgra: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub stride: u32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct CaptureBufferSpec {
    format: wl_shm::Format,
    width: u32,
    height: u32,
    stride: u32,
}

impl CaptureBufferSpec {
    fn from_offer(
        format: WEnum<wl_shm::Format>,
        width: u32,
        height: u32,
        stride: u32,
    ) -> Result<Self, String> {
        let format = match format {
            WEnum::Value(format @ (wl_shm::Format::Argb8888 | wl_shm::Format::Xrgb8888)) => format,
            other => return Err(format!("unsupported screencopy SHM format: {other:?}")),
        };
        Ok(Self {
            format,
            width,
            height,
            stride,
        })
    }
}

#[cfg(test)]
#[test]
fn capture_buffer_reuse_requires_the_compositor_format_to_match() {
    use wl_shm::Format;

    let from_offer = |format| CaptureBufferSpec::from_offer(format, 1920, 1080, 7680);
    let argb = from_offer(WEnum::Value(Format::Argb8888)).unwrap();
    let xrgb = from_offer(WEnum::Value(Format::Xrgb8888)).unwrap();
    assert_eq!(argb.format, Format::Argb8888);
    assert_eq!(xrgb.format, Format::Xrgb8888);
    assert!(argb != xrgb);
    assert!(from_offer(WEnum::Value(Format::Rgb565)).is_err());
}

struct ShmBuffer {
    _fd: OwnedFd,
    map: *mut u8,
    map_len: usize,
    pool: wl_shm_pool::WlShmPool,
    buffer: wl_buffer::WlBuffer,
    spec: CaptureBufferSpec,
}

// SAFETY: the mapping is owned exclusively by this struct and only touched
// from the capture thread that owns the ScreenCopier.
unsafe impl Send for ShmBuffer {}

impl ShmBuffer {
    fn create(
        shm: &wl_shm::WlShm,
        qh: &QueueHandle<CaptureState>,
        spec: CaptureBufferSpec,
    ) -> Result<Self, String> {
        let CaptureBufferSpec {
            format,
            width,
            height,
            stride,
        } = spec;
        let map_len = stride as usize * height as usize;
        let fd = make_memfd(map_len)?;
        // SAFETY: mmap of a private memfd we just sized; unmapped in Drop.
        let map = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                map_len,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED,
                fd.as_raw_fd(),
                0,
            )
        };
        if map == libc::MAP_FAILED {
            return Err("mmap for capture buffer failed".into());
        }
        let pool = shm.create_pool(fd.as_fd(), map_len as i32, qh, ());
        let buffer = pool.create_buffer(
            0,
            width as i32,
            height as i32,
            stride as i32,
            format,
            qh,
            (),
        );
        Ok(Self {
            _fd: fd,
            map: map.cast(),
            map_len,
            pool,
            buffer,
            spec,
        })
    }

    fn read_out(&self, y_invert: bool) -> Vec<u8> {
        let len = self.map_len;
        // SAFETY: mapped above, valid for map_len bytes.
        let mapped = unsafe { std::slice::from_raw_parts(self.map, len) };
        if y_invert {
            let mut out = mapped.to_vec();
            let stride = self.spec.stride as usize;
            let rows = self.spec.height as usize;
            for row in 0..rows {
                let src = (rows - 1 - row) * stride;
                out[row * stride..(row + 1) * stride].copy_from_slice(&mapped[src..src + stride]);
            }
            out
        } else {
            mapped.to_vec()
        }
    }
}

impl Drop for ShmBuffer {
    fn drop(&mut self) {
        self.buffer.destroy();
        self.pool.destroy();
        // SAFETY: paired with the mmap in create().
        unsafe {
            let _ = libc::munmap(self.map.cast(), self.map_len);
        }
    }
}

fn make_memfd(size: usize) -> Result<OwnedFd, String> {
    let name = std::ffi::CString::new("leftcar-capture").map_err(|e| e.to_string())?;
    // SAFETY: memfd_create with a C name; the fd is owned and closed on drop.
    let fd = unsafe { libc::memfd_create(name.as_ptr(), 0) };
    if fd < 0 {
        return Err("memfd_create failed".into());
    }
    let fd = unsafe { OwnedFd::from_raw_fd(fd) };
    if unsafe { libc::ftruncate(fd.as_raw_fd(), size as libc::off_t) } != 0 {
        return Err("ftruncate for capture buffer failed".into());
    }
    Ok(fd)
}

#[derive(Default)]
struct CaptureState {
    // (unsafe impl Send below: ShmBuffer owns a raw mapping used only from
    // the thread that owns the ScreenCopier.)
    manager: Option<ZwlrScreencopyManagerV1>,
    shm: Option<wl_shm::WlShm>,
    seat: Option<wl_seat::WlSeat>,
    scan: ScanState,
    target: Option<u32>,
    buffer: Option<ShmBuffer>,
    buffer_meta: Option<CaptureBufferSpec>,
    ready: Option<Result<CapturedFrame, String>>,
    failed: Option<String>,
    y_invert: bool,
}

// SAFETY: the raw mapping in ShmBuffer never leaves the capture thread that
// owns the ScreenCopier; the compositor shares the contents via the memfd.
unsafe impl Send for CaptureState {}

pub(crate) struct ScreenCopier {
    conn: Connection,
    queue: wayland_client::EventQueue<CaptureState>,
    state: CaptureState,
}

impl ScreenCopier {
    /// Bind globals and resolve `output_name` as the capture target.
    pub(crate) fn new(output_name: &str) -> Result<Self, String> {
        let conn = Connection::connect_to_env().map_err(|e| format!("Wayland connect: {e}"))?;
        let (globals, queue) = registry_queue_init::<CaptureState>(&conn)
            .map_err(|e| format!("Wayland registry: {e}"))?;
        let mut state = CaptureState::default();
        let qh = queue.handle();
        // Collect what to bind first (the with_list borrow ends), then bind.
        #[derive(Clone, Copy, PartialEq)]
        enum Bind {
            Shm,
            Screencopy,
            Seat,
        }
        let mut plan: Vec<Bind> = Vec::new();
        globals.contents().with_list(|list| {
            for global in list {
                let kind = match global.interface.as_str() {
                    "wl_shm" => Some(Bind::Shm),
                    "zwlr_screencopy_manager_v1" => Some(Bind::Screencopy),
                    "wl_seat" => Some(Bind::Seat),
                    _ => None,
                };
                if let Some(kind) = kind {
                    if !plan.contains(&kind) {
                        plan.push(kind);
                    }
                }
            }
        });
        for kind in plan {
            match kind {
                Bind::Shm => {
                    state.shm = Some(globals.bind(&qh, 1..=1, ()).map_err(|e| e.to_string())?);
                }
                Bind::Screencopy => {
                    state.manager = Some(globals.bind(&qh, 1..=3, ()).map_err(|e| e.to_string())?);
                }
                Bind::Seat => {
                    state.seat = Some(
                        globals
                            .bind::<wl_seat::WlSeat, CaptureState, _>(&qh, 1..=1, ())
                            .map_err(|e| e.to_string())?,
                    );
                }
            }
        }
        if state.manager.is_none() {
            return Err("compositor does not advertise zwlr_screencopy_manager_v1 (a wlroots-based compositor like Hyprland is required)".into());
        }
        if state.shm.is_none() {
            return Err("compositor does not advertise wl_shm".into());
        }

        // GlobalList only yields the first wl_output, so a second registry on the
        // same queue announces every output for per-name binding.
        let _outputs_registry = conn
            .display()
            .get_registry::<(), CaptureState>(&queue.handle(), ());
        let mut copier = Self { conn, queue, state };
        copier.roundtrip()?;
        copier.roundtrip()?;
        copier.resolve_target(output_name)?;
        Ok(copier)
    }

    fn roundtrip(&mut self) -> Result<(), String> {
        self.queue
            .roundtrip(&mut self.state)
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    fn resolve_target(&mut self, name: &str) -> Result<(), String> {
        let matches: Vec<u32> = self
            .state
            .scan
            .outputs
            .iter()
            .filter(|(_, output)| {
                output.done.as_ref().and_then(|scan| scan.name.as_deref()) == Some(name)
            })
            .map(|(pid, _)| *pid)
            .collect();
        let pid = match matches.len() {
            1 => matches[0],
            0 => {
                let known: Vec<String> = self
                    .state
                    .scan
                    .outputs
                    .values()
                    .filter_map(|output| output.done.as_ref()?.name.clone())
                    .collect();
                return Err(format!("output {name} not found (present: {known:?})"));
            }
            _ => return Err(format!("output name {name} is ambiguous")),
        };
        self.state.target = Some(pid);
        Ok(())
    }

    /// Capture one frame. Blocks until the compositor delivers it (typically
    /// a few ms at 1080p) or a deadline passes.
    pub(crate) fn capture(&mut self) -> Result<CapturedFrame, String> {
        self.state.ready = None;
        self.state.buffer_meta = None;
        self.state.failed = None;
        self.state.y_invert = false;

        let manager = self
            .state
            .manager
            .clone()
            .ok_or("screencopy manager disappeared")?;
        if let Some(guard) = self.conn.prepare_read() {
            match guard.read() {
                Ok(_) => {}
                Err(wayland_client::backend::WaylandError::Io(e))
                    if e.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(e) => return Err(e.to_string()),
            }
        }
        self.queue
            .dispatch_pending(&mut self.state)
            .map_err(|e| e.to_string())?;
        let target = self.state.target.ok_or("capture output removed")?;
        let output = &self
            .state
            .scan
            .outputs
            .get(&target)
            .ok_or("capture output removed")?
            .proxy;
        // overlay_cursor = 0: the viewer draws its own pointer; the macOS and
        // Windows paths likewise stream content without a baked-in cursor.
        let frame = manager.capture_output(0, output, &self.queue.handle(), ());
        let result = self.copy_frame(&frame);
        frame.destroy();
        result
    }

    fn copy_frame(&mut self, frame: &ZwlrScreencopyFrameV1) -> Result<CapturedFrame, String> {
        let deadline = Instant::now() + Duration::from_secs(2);
        // Requests sit in the outbound buffer until an explicit flush; without
        // this the compositor never sees the capture request.
        self.conn.flush().map_err(|e| e.to_string())?;

        loop {
            self.queue
                .dispatch_pending(&mut self.state)
                .map_err(|e| e.to_string())?;
            if self.state.target.is_none() {
                return Err("capture output removed".into());
            }
            if let Some(result) = self.state.ready.take() {
                return result;
            }
            if let Some(error) = self.state.failed.take() {
                return Err(error);
            }
            // The frame's buffer event names the required dimensions; allocate
            // once and submit the copy request for exactly one buffer.
            if let Some(spec) = self.state.buffer_meta.take() {
                if !matches!(&self.state.buffer, Some(buffer) if buffer.spec == spec) {
                    let shm = self.state.shm.clone().ok_or("wl_shm disappeared")?;
                    self.state.buffer = Some(ShmBuffer::create(&shm, &self.queue.handle(), spec)?);
                }
                let buffer = self
                    .state
                    .buffer
                    .as_ref()
                    .map(|b| &b.buffer)
                    .ok_or("capture buffer missing")?;
                frame.copy(buffer);
                self.conn.flush().map_err(|e| e.to_string())?;
            }
            if Instant::now() >= deadline {
                return Err("screencopy frame did not arrive within 2s".into());
            }
            match self.conn.prepare_read() {
                Some(guard) => {
                    // Bounded wait: a compositor that never answers the copy
                    // must not leave the session thread stuck in read().
                    let fd = guard.connection_fd();
                    let mut poll_fd = libc::pollfd {
                        fd: fd.as_raw_fd(),
                        events: libc::POLLIN,
                        revents: 0,
                    };
                    let readable = unsafe { libc::poll(&mut poll_fd, 1, 50) };
                    if readable > 0 {
                        guard.read().map_err(|e| format!("Wayland read: {e}"))?;
                    }
                }
                None => std::thread::sleep(Duration::from_millis(1)),
            }
        }
    }
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for CaptureState {
    fn event(
        _state: &mut Self,
        _registry: &wl_registry::WlRegistry,
        _event: wl_registry::Event,
        _data: &GlobalListContents,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_registry::WlRegistry, ()> for CaptureState {
    fn event(
        state: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _data: &(),
        _conn: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if matches!(event, wl_registry::Event::GlobalRemove { name } if state.target == Some(name))
        {
            state.target = None;
        }
        state.scan.registry_event(registry, event, qh);
    }
}

impl Dispatch<wl_shm::WlShm, ()> for CaptureState {
    fn event(
        _state: &mut Self,
        _shm: &wl_shm::WlShm,
        _event: wl_shm::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_shm_pool::WlShmPool, ()> for CaptureState {
    fn event(
        _state: &mut Self,
        _pool: &wl_shm_pool::WlShmPool,
        _event: wl_shm_pool::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_buffer::WlBuffer, ()> for CaptureState {
    fn event(
        _state: &mut Self,
        _buffer: &wl_buffer::WlBuffer,
        _event: wl_buffer::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_seat::WlSeat, ()> for CaptureState {
    fn event(
        _state: &mut Self,
        _seat: &wl_seat::WlSeat,
        _event: wl_seat::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_output::WlOutput, u32> for CaptureState {
    fn event(
        state: &mut Self,
        _output: &wl_output::WlOutput,
        event: wl_output::Event,
        name: &u32,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        state.scan.update(*name, event);
    }
}

impl Dispatch<ZwlrScreencopyManagerV1, ()> for CaptureState {
    fn event(
        _state: &mut Self,
        _manager: &ZwlrScreencopyManagerV1,
        _event: wayland_protocols_wlr::screencopy::v1::client::zwlr_screencopy_manager_v1::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZwlrScreencopyFrameV1, ()> for CaptureState {
    fn event(
        state: &mut Self,
        _frame: &ZwlrScreencopyFrameV1,
        event: wayland_protocols_wlr::screencopy::v1::client::zwlr_screencopy_frame_v1::Event,
        _data: &(),
        _conn: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        match event {
            wayland_protocols_wlr::screencopy::v1::client::zwlr_screencopy_frame_v1::Event::Buffer {
                format,
                width,
                height,
                stride,
            } => match CaptureBufferSpec::from_offer(format, width, height, stride) {
                Ok(spec) => state.buffer_meta = Some(spec),
                Err(error) => state.failed = Some(error),
            },
            wayland_protocols_wlr::screencopy::v1::client::zwlr_screencopy_frame_v1::Event::Flags {
                flags,
            } => match flags {
                WEnum::Value(flags) => {
                    state.y_invert = flags.contains(
                        wayland_protocols_wlr::screencopy::v1::client::zwlr_screencopy_frame_v1::Flags::YInvert,
                    );
                }
                WEnum::Unknown(_) => {}
            },
            wayland_protocols_wlr::screencopy::v1::client::zwlr_screencopy_frame_v1::Event::Ready { .. } => {
                // The copy target's dimensions live in the ShmBuffer; the
                // buffer_metadata slot was already consumed by the allocation
                // loop by the time Ready is processed.
                let result = match &state.buffer {
                    Some(buffer) => {
                        let bgra = buffer.read_out(state.y_invert);
                        Ok(CapturedFrame {
                            bgra,
                            width: buffer.spec.width,
                            height: buffer.spec.height,
                            stride: buffer.spec.stride,
                        })
                    }
                    None => Err("screencopy finished without a buffer".into()),
                };
                state.ready = Some(result);
            }
            wayland_protocols_wlr::screencopy::v1::client::zwlr_screencopy_frame_v1::Event::Failed => {
                state.failed = Some("compositor refused the capture (output gone or blocked)".into());
            }
            _ => {}
        }
        let _ = qh;
    }
}

// ---------------------------------------------------------------------------
// Virtual input devices (wlr-virtual-pointer + virtual keyboard)
// ---------------------------------------------------------------------------

#[derive(Default)]
struct InputState {
    seat: Option<wl_seat::WlSeat>,
    pointer_manager: Option<ZwlrVirtualPointerManagerV1>,
    keyboard_manager: Option<ZwpVirtualKeyboardManagerV1>,
    pointer: Option<ZwlrVirtualPointerV1>,
    keyboard: Option<ZwpVirtualKeyboardV1>,
    keymap_uploaded: bool,
    start: Option<Instant>,
}

/// One connection owning a virtual pointer and a virtual keyboard. Both are
/// created against the first advertised wl_seat.
pub(crate) struct VirtualInput {
    conn: Connection,
    queue: wayland_client::EventQueue<InputState>,
    state: InputState,
}

impl VirtualInput {
    pub(crate) fn new() -> Result<Self, String> {
        let conn = Connection::connect_to_env().map_err(|e| format!("Wayland connect: {e}"))?;
        let (globals, queue) = registry_queue_init::<InputState>(&conn)
            .map_err(|e| format!("Wayland registry: {e}"))?;
        let mut state = InputState::default();
        let qh = queue.handle();
        // Record what to bind inside with_list and bind after it returns:
        // GlobalList::bind locks the same globals mutex the closure holds.
        let (has_seat, has_pointer, has_keyboard) = globals.contents().with_list(|list| {
            let mut seat = false;
            let mut pointer = false;
            let mut keyboard = false;
            for global in list {
                match global.interface.as_str() {
                    "wl_seat" => seat = true,
                    "zwlr_virtual_pointer_manager_v1" => pointer = true,
                    "zwp_virtual_keyboard_manager_v1" => keyboard = true,
                    _ => {}
                }
            }
            (seat, pointer, keyboard)
        });
        if has_seat {
            state.seat = globals.bind(&qh, 1..=1, ()).ok();
        }
        if has_pointer {
            state.pointer_manager = globals.bind(&qh, 1..=2, ()).ok();
        }
        if has_keyboard {
            state.keyboard_manager = globals.bind(&qh, 1..=1, ()).ok();
        }
        if state.pointer_manager.is_none() || state.keyboard_manager.is_none() {
            return Err(
                "compositor does not advertise virtual input protocols (zwlr_virtual_pointer / zwp_virtual_keyboard)"
                    .into(),
            );
        }
        let Some(seat) = state.seat.clone() else {
            return Err("compositor does not advertise a wl_seat".into());
        };
        state.pointer = Some(
            state
                .pointer_manager
                .as_ref()
                .expect("checked above")
                .create_virtual_pointer(Some(&seat), &qh, ()),
        );
        state.keyboard = Some(
            state
                .keyboard_manager
                .as_ref()
                .expect("checked above")
                .create_virtual_keyboard(&seat, &qh, ()),
        );
        state.start = Some(Instant::now());
        let mut devices = Self { conn, queue, state };
        devices
            .queue
            .roundtrip(&mut devices.state)
            .map_err(|e| e.to_string())?;
        Ok(devices)
    }

    fn now_ms(&self) -> u32 {
        self.state
            .start
            .map(|start| start.elapsed().as_millis() as u32)
            .unwrap_or(0)
    }

    fn flush(&mut self) -> Result<(), String> {
        self.conn.flush().map_err(|e| e.to_string())
    }

    /// Dispatch pending events briefly so errors (protocol violations) surface
    /// instead of silently queueing. Non-blocking.
    fn drain(&mut self) -> Result<(), String> {
        self.queue
            .dispatch_pending(&mut self.state)
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    /// Absolute motion in the given coordinate extents, followed by a frame.
    pub(crate) fn move_absolute(
        &mut self,
        x: u32,
        y: u32,
        extent_w: u32,
        extent_h: u32,
    ) -> Result<(), String> {
        let pointer = self.state.pointer.as_ref().ok_or("virtual pointer gone")?;
        let time = self.now_ms();
        pointer.motion_absolute(time, x, y, extent_w, extent_h);
        pointer.frame();
        self.flush()?;
        self.drain()
    }

    /// Evdev button code (BTN_LEFT 0x110 ...) with pressed state.
    pub(crate) fn button(&mut self, code: u32, pressed: bool) -> Result<(), String> {
        let pointer = self.state.pointer.as_ref().ok_or("virtual pointer gone")?;
        let time = self.now_ms();
        let state = if pressed {
            wayland_client::protocol::wl_pointer::ButtonState::Pressed
        } else {
            wayland_client::protocol::wl_pointer::ButtonState::Released
        };
        pointer.button(time, code, state);
        pointer.frame();
        self.flush()?;
        self.drain()
    }

    /// Wheel motion in lines; positive vertical means "scroll content up"
    /// (the wire's sign convention), Wayland's axis grows downward.
    pub(crate) fn wheel(
        &mut self,
        vertical_lines: f64,
        horizontal_lines: f64,
    ) -> Result<(), String> {
        const PIXELS_PER_LINE: f64 = 40.0;
        let pointer = self.state.pointer.as_ref().ok_or("virtual pointer gone")?;
        let time = self.now_ms();
        if vertical_lines != 0.0 {
            pointer.axis_source(wayland_client::protocol::wl_pointer::AxisSource::Wheel);
            pointer.axis(
                time,
                wayland_client::protocol::wl_pointer::Axis::VerticalScroll,
                -vertical_lines * PIXELS_PER_LINE,
            );
            pointer.frame();
        }
        if horizontal_lines != 0.0 {
            pointer.axis_source(wayland_client::protocol::wl_pointer::AxisSource::Wheel);
            pointer.axis(
                time,
                wayland_client::protocol::wl_pointer::Axis::HorizontalScroll,
                -horizontal_lines * PIXELS_PER_LINE,
            );
            pointer.frame();
        }
        self.flush()?;
        self.drain()
    }

    /// Upload a fresh xkb keymap (xkb_v1 text). Needed before any key event
    /// and whenever dynamically assigned unicode keycodes change.
    pub(crate) fn set_keymap(&mut self, keymap: &str) -> Result<(), String> {
        if self.state.keymap_uploaded {
            if let Some(old) = self.state.keyboard.take() {
                old.destroy();
            }
            let seat = self.state.seat.as_ref().ok_or("wl_seat gone")?;
            let manager = self
                .state
                .keyboard_manager
                .as_ref()
                .ok_or("virtual keyboard manager gone")?;
            let qh = self.queue.handle();
            self.state.keyboard = Some(manager.create_virtual_keyboard(seat, &qh, ()));
        }
        let keyboard = self
            .state
            .keyboard
            .as_ref()
            .ok_or("virtual keyboard gone")?;
        let mut bytes = Vec::with_capacity(keymap.len() + 1);
        bytes.extend_from_slice(keymap.as_bytes());
        bytes.push(0);
        let fd = make_memfd(bytes.len())?;
        let mut written = 0usize;
        while written < bytes.len() {
            let chunk = unsafe {
                libc::write(
                    fd.as_raw_fd(),
                    bytes[written..].as_ptr().cast(),
                    bytes.len() - written,
                )
            };
            if chunk <= 0 {
                return Err("keymap write failed".into());
            }
            written += chunk as usize;
        }
        // wl_keyboard keymap format 1 = xkb_v1; the compositor maps it read-only.
        keyboard.keymap(
            wayland_client::protocol::wl_keyboard::KeymapFormat::XkbV1,
            fd.as_fd(),
            bytes.len() as u32,
        );
        self.state.keymap_uploaded = true;
        self.queue
            .roundtrip(&mut self.state)
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    /// Notify the compositor of explicit depressed/latched/locked XKB modifier state.
    pub(crate) fn modifiers(
        &mut self,
        depressed: u32,
        latched: u32,
        locked: u32,
        group: u32,
    ) -> Result<(), String> {
        let keyboard = self
            .state
            .keyboard
            .as_ref()
            .ok_or("virtual keyboard gone")?;
        keyboard.modifiers(depressed, latched, locked, group);
        self.flush()?;
        self.drain()
    }

    /// Press or release a key. `evdev_code` is the raw Linux input.h keycode
    /// expected by `zwp_virtual_keyboard_v1::key` (compositor adds the +8 XKB offset).
    pub(crate) fn key(&mut self, evdev_code: u16, pressed: bool) -> Result<(), String> {
        let keyboard = self
            .state
            .keyboard
            .as_ref()
            .ok_or("virtual keyboard gone")?;
        let time = self.now_ms();
        // The wlr XML types `state` as a plain uint: 1 = pressed, 0 = released
        // (wl_keyboard.key_state values).
        let state: u32 = u32::from(pressed);
        keyboard.key(time, u32::from(evdev_code), state);
        self.flush()?;
        self.drain()
    }
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for InputState {
    fn event(
        _state: &mut Self,
        _registry: &wl_registry::WlRegistry,
        _event: wl_registry::Event,
        _data: &GlobalListContents,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_seat::WlSeat, ()> for InputState {
    fn event(
        _state: &mut Self,
        _seat: &wl_seat::WlSeat,
        _event: wl_seat::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZwlrVirtualPointerManagerV1, ()> for InputState {
    fn event(
        _state: &mut Self,
        _manager: &ZwlrVirtualPointerManagerV1,
        _event: wayland_protocols_wlr::virtual_pointer::v1::client::zwlr_virtual_pointer_manager_v1::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZwlrVirtualPointerV1, ()> for InputState {
    fn event(
        _state: &mut Self,
        _pointer: &ZwlrVirtualPointerV1,
        _event: zwlr_virtual_pointer_v1::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZwpVirtualKeyboardManagerV1, ()> for InputState {
    fn event(
        _state: &mut Self,
        _manager: &ZwpVirtualKeyboardManagerV1,
        _event: virtual_keyboard::zwp_virtual_keyboard_manager_v1::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZwpVirtualKeyboardV1, ()> for InputState {
    fn event(
        _state: &mut Self,
        _keyboard: &ZwpVirtualKeyboardV1,
        _event: virtual_keyboard::zwp_virtual_keyboard_v1::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}
