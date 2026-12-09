#[cfg(test)]
mod tests;
use super::*;
use std::{
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
    time::{Duration, Instant},
};
use viewer_desktop::{DecodedFrame, EventReceiver, InputEvent, SourceSelector, ViewerEvent};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
enum Phase {
    Connecting,
    ViewOnly,
    PendingControl,
    Controlling,
    Ended,
    Failed,
}
impl Phase {
    fn terminal(self) -> bool {
        matches!(self, Self::Failed | Self::Ended)
    }
}
#[derive(Default)]
struct Access {
    enabled: bool,
    captured: bool,
    capture_requested: bool,
    buttons: u32,
}
impl Access {
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    fn request_capture(&mut self, inside: bool, button: Option<(u8, bool)>) -> bool {
        let click =
            self.enabled && !self.captured && inside && button.is_some_and(|(_, down)| down);
        self.capture_requested |= click;
        click
    }
    fn capture(&mut self, active: bool) -> bool {
        self.captured = active && self.enabled && (self.captured || self.capture_requested);
        self.capture_requested = false;
        if !self.captured {
            self.buttons = 0;
        }
        self.captured
    }
}
struct Live {
    phase: Phase,
    access: Access,
    reason: Option<String>,
    recovery: Option<String>,
    actual: Option<[u32; 3]>,
    approval_deadline: Option<Instant>,
    releasing: bool,
    reconfiguring: bool,
    deferred_control: Option<bool>,
    diagnostic: Option<String>,
    last_request: Option<[u32; 3]>,
    viewport: [u32; 2],
    source: Option<[u32; 2]>,
    hz: u32,
    resized: Instant,
    stats: Option<Value>,
}
impl Live {
    fn input_status(&mut self, enabled: bool) -> bool {
        if (enabled && self.releasing) || (!enabled && self.deferred_control == Some(true)) {
            return false;
        }
        if !enabled {
            self.access.capture(false);
        }
        self.access.enabled = enabled;
        if self.phase == Phase::Connecting {
            return false;
        }
        self.releasing = false;
        self.deferred_control = None;
        self.approval_deadline = None;
        self.reason =
            (!enabled && self.phase == Phase::PendingControl).then(|| "control rejected".into());
        let phase = if enabled {
            Phase::Controlling
        } else {
            Phase::ViewOnly
        };
        let changed = self.phase != phase;
        self.phase = phase;
        changed
    }
    fn command_error(&mut self, message: String) -> Option<Value> {
        if std::mem::take(&mut self.reconfiguring) || self.phase == Phase::PendingControl {
            self.diagnostic = Some(message.clone());
            return Some(json!({"kind":"diagnostic", "message":message}));
        }
        if std::mem::take(&mut self.releasing) {
            self.access.capture(false);
            self.access.enabled = true;
            return Some(
                json!({"kind":"control","action":"release","state":"failed","message":message}),
            );
        }
        None
    }
    fn first_frame(&mut self) -> bool {
        if self.phase != Phase::Connecting || self.actual.is_none() {
            return false;
        }
        self.phase = if self.access.enabled {
            Phase::Controlling
        } else {
            Phase::ViewOnly
        };
        true
    }
    fn terminate(&self) -> Phase {
        if self.phase == Phase::Connecting {
            Phase::Failed
        } else {
            Phase::Ended
        }
    }
    fn expire_control(&mut self, now: Instant) -> bool {
        if self.phase != Phase::PendingControl || !self.approval_deadline.is_some_and(|d| now >= d)
        {
            return false;
        }
        self.phase = Phase::ViewOnly;
        self.reason = Some("control request expired".into());
        self.deferred_control = None;
        self.approval_deadline = None;
        true
    }
    fn new() -> Self {
        Self {
            phase: Phase::Connecting,
            access: Access::default(),
            reason: None,
            recovery: None,
            actual: None,
            approval_deadline: None,
            releasing: false,
            reconfiguring: false,
            deferred_control: None,
            diagnostic: None,
            last_request: None,
            viewport: [960, 510],
            source: None,
            hz: 0,
            resized: Instant::now(),
            stats: None,
        }
    }
}
pub struct Stream {
    pub label: String,
    pub(super) events: ViewerEvents,
    app: tauri::AppHandle,
    pub computer: Computer,
    pub display: Display,
    pub key: String,
    pub layout: Mutex<Layout>,
    udp_ports: ViewerUdpPorts,
    dir: PathBuf,
    live: Mutex<Live>,
    pub frame: Mutex<Option<DecodedFrame>>,
    handle: Arc<DesktopViewerHandle>,
    metrics: decoder::Metrics,
    pub upload_us: AtomicU64,
    pub presented: AtomicU64,
    pub closed: AtomicBool,
}
impl Stream {
    pub fn new(
        app: tauri::AppHandle,
        label: String,
        computer: Computer,
        display: Display,
        layout: Layout,
        udp_ports: ViewerUdpPorts,
    ) -> Result<(Arc<Self>, EventReceiver), String> {
        let (metrics, decoder) = decoder::open()?;
        let mut h = DesktopViewer::start(
            EngineOptions {
                target: computer.target(),
                decoder: Some(decoder),
            },
            ports()?.with_udp_ports(udp_ports),
        );
        let rx = std::mem::take(&mut h.events);
        Ok((
            Arc::new(Self {
                label,
                events: ViewerEvents::default(),
                app,
                key: Layout::key(&computer, &display),
                computer,
                display,
                layout: Mutex::new(layout),
                udp_ports,
                dir: dir()?,
                live: Mutex::new(Live::new()),
                frame: Mutex::default(),
                metrics,
                upload_us: AtomicU64::default(),
                presented: AtomicU64::default(),
                handle: Arc::new(h),
                closed: AtomicBool::default(),
            }),
            rx,
        ))
    }
    pub fn edit_layout(&self, f: impl FnOnce(&mut Layout)) -> Result<(), String> {
        let mut l = self.layout.lock().unwrap();
        let mut new = *l;
        f(&mut new);
        if new != *l {
            layout::save(&self.dir, &self.key, new)?;
            *l = new;
        }
        Ok(())
    }
    fn emit(&self, v: Value) {
        if !self.closed.load(Ordering::Acquire) {
            self.events.send(v);
        }
    }
    fn status(&self, s: &Live) -> Value {
        let mut v =
            json!({"state":s.phase,"decoder":self.metrics.name(),"udpPorts":self.udp_ports});
        if let Some([w, h, f]) = s.actual {
            v["width"] = w.into();
            v["height"] = h.into();
            v["fps"] = f.into();
        }
        if let Some(r) = &s.reason {
            v["reason"] = r.clone().into();
        }
        if let Some(r) = &s.diagnostic {
            v["diagnostic"] = r.clone().into();
        }
        if let Some(r) = &s.recovery {
            v["recovery"] = r.clone().into();
        }
        v
    }
    fn notify(&self, s: &Live) {
        let mut v = self.status(s);
        v["kind"] = "stream".into();
        self.emit(v)
    }
    pub fn snapshot(&self) -> Value {
        let s = self.live.lock().unwrap();
        let mut v = preferences(*self.layout.lock().unwrap());
        v["stream"] = self.status(&s);
        v["computer"] = json!(self.computer);
        v["display"] = json!(self.display);
        if let Some(stats) = &s.stats {
            v["stats"] = stats.clone();
        }
        v
    }
    pub fn capture(&self, active: bool) {
        let mut s = self.live.lock().unwrap();
        self.set_capture(&mut s, active);
    }
    fn set_capture(&self, s: &mut Live, active: bool) {
        let capture = s.access.capture(active);
        if !capture {
            let _ = self
                .handle
                .send(ViewerCommand::SendInput(InputEvent::ReleaseAll));
        }
        self.emit(json!({"kind":"capture","active":capture}));
    }
    pub fn input(&self, input: InputEvent) -> Result<(), String> {
        let s = self.live.lock().unwrap();
        if s.access.enabled && s.access.captured {
            self.handle
                .send(ViewerCommand::SendInput(input))
                .map_err(msg)?;
        }
        Ok(())
    }
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub fn pointer(&self, position: Option<(u16, u16, bool)>, button: Option<(u8, bool)>) {
        let Some((x, y, inside)) = position else {
            return;
        };
        let mut s = self.live.lock().unwrap();
        if !s.access.enabled {
            return;
        }
        if s.access.request_capture(inside, button) {
            self.emit(json!({"kind":"capture","active":false,"click":true}));
        }
        if !s.access.captured {
            return;
        }
        let e = if let Some((mask, down)) = button {
            if (down && !inside) || (!down && s.access.buttons & u32::from(mask) == 0) {
                return;
            }
            if down {
                s.access.buttons |= u32::from(mask)
            } else {
                s.access.buttons &= !u32::from(mask)
            }
            InputEvent::PointerButton {
                x,
                y,
                button: mask,
                down,
            }
        } else {
            if !inside && s.access.buttons == 0 {
                return;
            }
            InputEvent::PointerMove {
                x,
                y,
                buttons: s.access.buttons,
            }
        };
        let _ = self.handle.send(ViewerCommand::SendInput(e));
    }
    pub fn control(&self, request: bool) -> Result<(), String> {
        let mut s = self.live.lock().unwrap();
        if !matches!(
            (request, s.phase),
            (true, Phase::ViewOnly) | (false, Phase::Controlling)
        ) || s.releasing
        {
            return Err("no active stream".into());
        }
        if !request {
            self.set_capture(&mut s, false);
            s.access.enabled = false;
        }
        if s.reconfiguring {
            s.deferred_control = Some(request);
        } else if let Err(e) = self.send_control(request) {
            s.access.enabled = !request;
            return Err(e);
        }
        s.reason = None;
        if request {
            s.phase = Phase::PendingControl;
            s.approval_deadline = Some(Instant::now() + Duration::from_secs(60));
        } else {
            s.releasing = true;
        }
        self.notify(&s);
        Ok(())
    }
    fn send_control(&self, request: bool) -> Result<(), String> {
        self.handle
            .send(if request {
                ViewerCommand::RequestControl
            } else {
                ViewerCommand::ReleaseControl
            })
            .map_err(msg)
    }
    pub fn retry(&self) -> Result<(), String> {
        let mut s = self.live.lock().unwrap();
        if !s.phase.terminal() {
            return Ok(());
        }
        self.handle.send(ViewerCommand::Disconnect).map_err(msg)?;
        let (viewport, hz) = (s.viewport, s.hz);
        *s = Live {
            viewport,
            hz,
            ..Live::new()
        };
        self.notify(&s);
        self.handle.send(ViewerCommand::Connect).map_err(msg)
    }
    fn finish(&self, s: &mut Live, phase: Phase, reason: String) {
        s.access.enabled = false;
        self.set_capture(s, false);
        s.phase = phase;
        s.actual = None;
        s.stats = None;
        s.reason = Some(reason);
        self.frame.lock().unwrap().take();
        native::visible(self.label.clone(), false);
        self.notify(s);
        if phase == Phase::Failed {
            let _ = self.handle.send(ViewerCommand::Disconnect);
        }
    }
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub fn failure(&self, reason: String) {
        self.finish(&mut self.live.lock().unwrap(), Phase::Failed, reason)
    }
    pub fn allocated(&self, px: [u32; 2], hz: u32) {
        let mut s = self.live.lock().unwrap();
        if s.viewport != px || s.hz != hz {
            s.viewport = px;
            s.hz = hz;
            s.resized = Instant::now();
        }
    }
    fn target(&self, s: &Live) -> [u32; 3] {
        layout::shape(
            s.source
                .unwrap_or([self.display.width, self.display.height]),
            s.viewport,
            self.layout.lock().unwrap().max_fps,
            s.hz,
        )
    }
    pub fn close(&self) {
        if self.closed.swap(true, Ordering::AcqRel) {
            return;
        }
        self.capture(false);
        stop(self.handle.clone());
    }
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub fn painted(&self, elapsed: Duration) {
        self.upload_us
            .store(elapsed.as_micros() as u64, Ordering::Relaxed);
        self.presented.fetch_add(1, Ordering::Relaxed);
        let _ = self.handle.send(ViewerCommand::FramePresented);
    }
    pub fn launch(self: &Arc<Self>, rx: EventReceiver) -> Result<(), String> {
        let s = self.clone();
        let lease = self.app.state::<ViewerState>().engines.track();
        std::thread::spawn(move || {
            s.run(&rx);
            let end = Instant::now() + Duration::from_secs(3);
            while Instant::now() < end
                && rx
                    .recv_timeout(end.saturating_duration_since(Instant::now()))
                    .is_ok()
            {}
            drop(lease);
        });
        self.handle.send(ViewerCommand::Connect).map_err(msg)
    }
    fn run(&self, rx: &EventReceiver) {
        let mut last = Instant::now();
        let mut stats = viewer_desktop::StreamStats::default();
        let mut drops = 0;
        while !self.closed.load(Ordering::Acquire) {
            let e = match rx.recv_timeout(Duration::from_millis(100)) {
                Ok(e) => Some(e),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => None,
                Err(_) => break,
            };
            let mut s = self.live.lock().unwrap();
            if self.closed.load(Ordering::Acquire) {
                break;
            }
            match e {
                Some(ViewerEvent::Frame(f)) if !s.phase.terminal() && s.actual.is_some() => {
                    let should_wake = self.frame.lock().unwrap().replace(f).is_none();
                    if s.first_frame() {
                        native::visible(self.label.clone(), true);
                        self.notify(&s);
                    }
                    if should_wake {
                        native::redraw(self.label.clone());
                    }
                }
                Some(ViewerEvent::Catalog(c)) if s.phase == Phase::Connecting => {
                    s.source = c
                        .displays
                        .iter()
                        .find(|d| {
                            self.display
                                .source_id
                                .as_ref()
                                .map_or(d.index == i64::from(self.display.index), |id| {
                                    d.source_id.as_ref() == Some(id)
                                })
                        })
                        .and_then(|d| {
                            Some([u32::try_from(d.width).ok()?, u32::try_from(d.height).ok()?])
                        })
                        .filter(|size| size.iter().all(|n| *n >= 2));
                    let [width, height, fps] = self.target(&s);
                    let source = self.display.source_id.clone().map_or(
                        SourceSelector::Index(self.display.index),
                        SourceSelector::Id,
                    );
                    s.last_request = Some([width, height, fps]);
                    if let Err(e) = self.handle.send(ViewerCommand::StartStream {
                        source,
                        width,
                        height,
                        fps,
                    }) {
                        self.finish(&mut s, Phase::Failed, msg(e));
                    }
                }
                Some(ViewerEvent::StreamStarted {
                    width, height, fps, ..
                }) => {
                    s.actual = Some([width, height, fps]);
                    last = Instant::now();
                    stats = Default::default();
                    drops = 0;
                    self.presented.store(0, Ordering::Relaxed);
                    self.notify(&s);
                }
                Some(ViewerEvent::InputStatus { enabled })
                    if s.actual.is_some() && !s.phase.terminal() =>
                {
                    if !enabled && s.access.captured {
                        self.set_capture(&mut s, false);
                    }
                    if s.input_status(enabled) {
                        self.notify(&s);
                    }
                }
                Some(ViewerEvent::Reconfigured {
                    width, height, fps, ..
                }) => {
                    s.reconfiguring = false;
                    s.diagnostic = None;
                    s.actual = Some([width, height, fps]);
                    self.emit(
                        json!({"kind":"reconfigured","width":width,"height":height,"fps":fps}),
                    );
                }
                Some(ViewerEvent::Terminated { reason })
                    if s.actual.is_some() && !s.phase.terminal() =>
                {
                    let phase = s.terminate();
                    self.finish(&mut s, phase, reason)
                }
                Some(ViewerEvent::Error(e)) if !s.phase.terminal() => {
                    let message = msg(e);
                    if let Some(event) = s.command_error(message.clone()) {
                        self.emit(event);
                    } else {
                        self.finish(&mut s, Phase::Failed, message);
                    }
                }
                Some(ViewerEvent::RecoveryPending { detail, .. }) => {
                    s.recovery = detail;
                    self.notify(&s);
                }
                Some(ViewerEvent::Stats(v)) => stats = v,
                Some(ViewerEvent::InputDropped { count }) => drops = count,
                _ => {}
            }
            if s.expire_control(Instant::now()) {
                self.notify(&s);
            }
            if let Some([width, height, stream_fps]) = s.actual.filter(|_| !s.phase.terminal()) {
                let target = self.target(&s);
                if !s.reconfiguring {
                    if let Some(request) = s.deferred_control.take() {
                        if let Err(e) = self.send_control(request) {
                            self.finish(&mut s, Phase::Failed, e);
                            continue;
                        }
                    }
                }
                if !s.reconfiguring
                    && !s.releasing
                    && s.phase != Phase::PendingControl
                    && s.resized.elapsed() >= Duration::from_millis(300)
                    && s.last_request != Some(target)
                {
                    s.last_request = Some(target);
                    if s.actual != Some(target) {
                        let [width, height, fps] = target;
                        match self
                            .handle
                            .send(ViewerCommand::Reconfigure { width, height, fps })
                        {
                            Ok(()) => s.reconfiguring = true,
                            Err(e) => {
                                self.finish(&mut s, Phase::Failed, msg(e));
                                continue;
                            }
                        }
                    }
                }
                let elapsed = last.elapsed();
                if elapsed >= Duration::from_secs(1) {
                    let v = json!({"kind":"stats","fps":self.presented.swap(0,Ordering::Relaxed) as f64/elapsed.as_secs_f64(),"rttMs":stats.rtt_ms,"aus":stats.access_units,"gaps":stats.frame_gaps,"decodeMs":self.metrics.micros.load(Ordering::Relaxed) as f64/1000.,"uploadMs":self.upload_us.load(Ordering::Relaxed) as f64/1000.,"inputDrops":drops.max(stats.reliable_input_drops),"decoder":self.metrics.name(),"width":width,"height":height,"streamFps":stream_fps});
                    s.stats = Some(v.clone());
                    self.emit(v);
                    last = Instant::now();
                }
            }
        }
    }
}
