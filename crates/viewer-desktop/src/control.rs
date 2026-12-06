use crate::{media::MediaThread, peer::Prepared, *};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    net::{SocketAddr, UdpSocket},
    time::{Duration, Instant},
};
use viewer_app_core::{
    control::{
        is_unauthorized_error,
        records::{CaptureBackendInfo, DisplayInfo},
        ControlError, ControlErrorKind,
    },
    pairing::{self, PairingApprovalResult, PairingFlowOptions},
    session::{ControlSession, HandleUnauthorizedContext},
};

const RECONNECT_DEADLINE: Duration = Duration::from_secs(2);

#[derive(serde::Serialize, Deserialize, PartialEq, Eq, Copy, Clone)]
#[serde(rename_all = "camelCase")]
struct OwnedSession {
    session: u32,
    viewer_addr: SocketAddr,
}
struct Engine {
    ports: EnginePorts,
    options: EngineOptions,
    control: Arc<ControlSession>,
    catalog: Option<CatalogView>,
    recovery_pending: Option<HostTarget>,
    live: Option<(OwnedSession, MediaThread)>,
    quality_state: String,
    unfinished_start: Option<(Option<u32>, SocketAddr)>,
    first_viewer_port: u16,
    socket_lease: Option<UdpSocket>,
    events: Events,
    last_poll: Instant,
    inputs: Inputs,
}
#[derive(Deserialize)]
struct WireDisplay {
    #[serde(default, rename = "sourceId", alias = "source_id")]
    source: Option<String>,
    #[serde(flatten)]
    display: DisplayInfo,
}
#[derive(Deserialize)]
struct WireCatalog {
    displays: Vec<WireDisplay>,
    #[serde(default, rename = "captureBackends", alias = "capture_backends")]
    backends: Vec<CaptureBackendInfo>,
    #[serde(flatten)]
    catalog: CatalogView,
}
fn parse_catalog(v: Value) -> Result<CatalogView, EngineError> {
    let wire: WireCatalog = serde_json::from_value(v)?;
    Ok(CatalogView {
        displays: wire
            .displays
            .into_iter()
            .map(|d| DisplayInfo {
                source_id: d.source,
                ..d.display
            })
            .collect(),
        capture_backends: wire.backends,
        ..wire.catalog
    })
}
fn state(msg: &str) -> EngineError {
    EngineError::State(msg.into())
}
pub(super) fn run(
    options: EngineOptions,
    ports: EnginePorts,
    rx: mpsc::Receiver<Submitted>,
    events: Events,
    inputs: Inputs,
) {
    let control = ControlSession::new(ports.core.clone());
    let mut e = Engine {
        ports,
        options,
        first_viewer_port: control.alloc_port(),
        control,
        catalog: None,
        recovery_pending: None,
        live: None,
        quality_state: String::new(),
        unfinished_start: None,
        socket_lease: None,
        events,
        last_poll: Instant::now(),
        inputs,
    };
    loop {
        if let Some((session, s)) = &e.live {
            let id = session.session;
            if s.thread.is_finished() {
                let result = e.finish();
                e.report(result);
            } else if e.last_poll.elapsed() >= Duration::from_secs(1) {
                e.last_poll = Instant::now();
                let result = e.poll_input(id);
                if let Err(err) = result {
                    let result = e.finish_with(Some(err));
                    e.report(result);
                }
            }
        }
        let command = if e.live.is_some() {
            match rx.recv_timeout(Duration::from_millis(20)) {
                Ok(c) => Some(c),
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(_) => None,
            }
        } else {
            rx.recv().ok()
        };
        let Some((command, cancel)) = command else {
            break;
        };
        if matches!(command, ViewerCommand::Shutdown) {
            break;
        }
        let result = e.command(command, cancel);
        if matches!(result, Err(EngineError::Unauthorized)) && e.live.is_some() {
            let result = e.finish_with(Some(EngineError::Unauthorized));
            e.report(result);
        } else {
            e.report(result);
        }
    }
    let result = e.finish();
    e.report(result);
    e.control.disconnect_host(None);
}
impl Engine {
    fn report(&self, result: Result<(), EngineError>) {
        if let Err(e) = result {
            let _ = self.events.send(ViewerEvent::Error(e));
        }
    }
    fn request(&self, name: &str, args: Option<&Value>) -> Result<Value, EngineError> {
        let client = self.control.control_client().ok_or_else(|| {
            ControlError::new(ControlErrorKind::Transport, "control connection closed")
        })?;
        let context = self.control.capture_request_context();
        match client.request_simple(name, args) {
            Ok(v) => Ok(v),
            Err(e) => {
                if is_unauthorized_error(&e) {
                    self.control
                        .handle_unauthorized(HandleUnauthorizedContext {
                            context: context.as_ref(),
                            mark_stale: true,
                            cancel: None,
                        })?;
                    return Err(EngineError::Unauthorized);
                }
                Err(e.into())
            }
        }
    }
    fn command(
        &mut self,
        cmd: ViewerCommand,
        cancel: Option<Arc<CancelToken>>,
    ) -> Result<(), EngineError> {
        let mut flow = PairingFlowOptions {
            cancel,
            ..Default::default()
        };
        match cmd {
            ViewerCommand::PairByCode { code, device_name } => {
                self.idle()?;
                self.disconnect();
                let mut ports = self.ports.core.clone();
                ports.device_name = device_name;
                let t = &self.options.target;
                pairing::pair_with_host_by_code(&ports, &t.host, t.port, &code, &flow)?;
                self.paired(t.clone())?;
            }
            ViewerCommand::PairWithQr { payload } => {
                self.idle()?;
                self.disconnect();
                let qr = pairing::parse_qr_payload(&payload)
                    .ok_or_else(|| state("invalid pairing QR payload"))?;
                let events = self.events.clone();
                let notified = std::sync::atomic::AtomicBool::new(false);
                flow.on_pending = Some(Arc::new(move || {
                    if !notified.swap(true, std::sync::atomic::Ordering::Relaxed) {
                        let _ = events.send(ViewerEvent::Pairing(PairingState::Pending));
                    }
                }));
                match pairing::pair_with_host_approval(&self.ports.core, &qr, &flow)? {
                    PairingApprovalResult::Approved { .. } => self.paired(HostTarget {
                        host: qr.host,
                        port: qr.port,
                    })?,
                    PairingApprovalResult::Rejected => {
                        let _ = self
                            .events
                            .send(ViewerEvent::Pairing(PairingState::Rejected));
                    }
                }
            }
            ViewerCommand::Connect => {
                self.idle()?;
                self.catalog = None;
                let t = &self.options.target;
                self.control.connect_host(&t.host, t.port, None, None)?;
                if let Err(error) = self.recover_sessions() {
                    if matches!(error, EngineError::Unauthorized) {
                        return Err(error);
                    }
                    self.recovery_pending = Some(t.clone());
                    let _ = self.events.send(ViewerEvent::RecoveryPending {
                        host: t.clone(),
                        detail: Some(error.to_string()),
                    });
                    if self.control.control_client().is_none() {
                        self.control.connect_host(&t.host, t.port, None, None)?;
                    }
                } else if self.recovery_pending.as_ref() == Some(t) {
                    self.recovery_pending = None;
                    let _ = self.events.send(ViewerEvent::RecoveryPending {
                        host: t.clone(),
                        detail: None,
                    });
                }
                let catalog = parse_catalog(self.request("getCatalog", None)?)?;
                self.catalog = Some(catalog.clone());
                let _ = self.events.send(ViewerEvent::Catalog(Box::new(catalog)));
            }
            ViewerCommand::StartStream {
                source,
                width,
                height,
                fps,
            } => self.start(source, width, height, fps)?,
            ViewerCommand::Reconfigure { width, height, fps } => {
                self.reconfigure(width, height, fps)?
            }
            ViewerCommand::RequestControl | ViewerCommand::ReleaseControl => {
                let id = self
                    .live
                    .as_ref()
                    .ok_or_else(|| state("no active stream"))?
                    .0
                    .session;
                let name = if matches!(cmd, ViewerCommand::ReleaseControl) {
                    "releaseInput"
                } else {
                    "requestInputEnable"
                };
                self.request(name, Some(&json!({"session":id})))?;
                self.poll_input(id)?;
            }
            ViewerCommand::FramePresented | ViewerCommand::SendInput(_) => unreachable!(),
            ViewerCommand::StopStream => {
                if self.live.is_some() {
                    self.finish()?;
                } else {
                    self.stop_saved()?;
                }
            }
            ViewerCommand::Disconnect => {
                let result = self.finish();
                self.disconnect();
                result?;
            }
            ViewerCommand::Shutdown => unreachable!(),
        }
        Ok(())
    }
    fn disconnect(&mut self) {
        self.control.disconnect_host(None);
        self.unfinished_start = None;
        self.socket_lease = None;
        self.catalog = None;
    }
    fn idle(&self) -> Result<(), EngineError> {
        if self.live.is_some() {
            Err(state("stop the active stream first"))
        } else {
            Ok(())
        }
    }
    fn paired(&mut self, t: HostTarget) -> Result<(), EngineError> {
        self.ports.remember(&t)?;
        self.options.target = t.clone();
        let _ = self
            .events
            .send(ViewerEvent::Pairing(PairingState::Paired(t)));
        Ok(())
    }
    fn reconfigure(&mut self, width: u32, height: u32, fps: u32) -> Result<(), EngineError> {
        let Some((owned, _)) = &self.live else {
            return Ok(());
        };
        let session = owned.session;
        let valid_shape = |w: u32, h: u32, f: u32| {
            [w, h]
                .into_iter()
                .all(|d| (2..=8192).contains(&d) && d.is_multiple_of(2))
                && (1..=90).contains(&f)
        };
        if !valid_shape(width, height, fps) {
            return Err(state(
                "invalid stream shape: expected even dimensions in 2..=8192 and fps in 1..=90",
            ));
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Reconfigured {
            session: u32,
            width: u32,
            height: u32,
            fps: u32,
            quality_state: String,
        }
        let args = json!({"session":session,"width":width,"height":height,"fps":fps,"qualityState":self.quality_state});
        let reply: Reconfigured =
            serde_json::from_value(self.request("reconfigureStream", Some(&args))?)?;
        if reply.session != session || !valid_shape(reply.width, reply.height, reply.fps) {
            return Err(state("invalid reconfigureStream response"));
        }
        self.quality_state = reply.quality_state;
        self.events
            .send(ViewerEvent::Reconfigured {
                session,
                width: reply.width,
                height: reply.height,
                fps: reply.fps,
            })
            .map_err(|_| state("viewer closed"))
    }
    fn start(
        &mut self,
        source: SourceSelector,
        width: u32,
        height: u32,
        fps: u32,
    ) -> Result<(), EngineError> {
        self.idle()?;
        if self.unfinished_start.is_some() {
            return Err(state("stop the previous stream first"));
        }
        let cat = self
            .catalog
            .as_ref()
            .ok_or_else(|| state("connect and load the catalog first"))?;
        let display = cat
            .displays
            .iter()
            .find(|d| match &source {
                SourceSelector::Index(i) => d.index == i64::from(*i),
                SourceSelector::Id(id) => d.source_id.as_ref() == Some(id),
            })
            .ok_or_else(|| state("display not in the host's granted catalog"))?;
        let remote = self
            .control
            .control_client()
            .and_then(|c| c.remote_address())
            .and_then(|s| s.parse::<SocketAddr>().ok())
            .ok_or_else(|| state("control peer address unavailable"))?;
        let mut key = [0; 32];
        self.ports.core.random.fill(&mut key);
        let socket = crate::peer::viewer_socket(self.first_viewer_port..=u16::MAX)?;
        let prepared = Prepared::bind(remote.ip(), key, socket.try_clone()?)?;
        let port = prepared.port;
        let route = std::net::UdpSocket::bind("0.0.0.0:0")?;
        route.connect(remote)?;
        let viewer = SocketAddr::new(route.local_addr()?.ip(), port);
        let mut args = json!({
            "sourceIndex": display.index, "viewerPort": port, "viewerIps": [viewer.ip().to_string()],
            "width": width, "height": height, "fps": fps, "mediaTransport": "udp", "mediaKey": URL_SAFE_NO_PAD.encode(key)
        });
        if let Some(id) = &display.source_id {
            args["sourceId"] = id.clone().into();
        }
        if let Some(b) = cat.capture_backends.first() {
            args["captureBackend"] = b.id.clone().into();
        }
        if cat.udp_stability_capabilities.as_ref().is_some_and(|c| {
            c["profiles"]
                .as_array()
                .is_some_and(|p| p.iter().any(|v| v == "auto"))
        }) {
            args["udpStability"] = json!({"profile":"auto","viewer":{"version":1,"maxFecParityShards":4,"splitFeedbackBytes":0}});
        }
        #[derive(Deserialize)]
        struct Started {
            session: u32,
            width: Option<u32>,
            height: Option<u32>,
            fps: Option<u32>,
            #[serde(rename = "qualityState")]
            quality_state: Option<String>,
        }
        let mut started_id = None;
        let response = self.request("startStream", Some(&args));
        let handoff = prepared.claim();
        let proved = handoff
            .as_ref()
            .is_ok_and(|(link, _)| link.peer().is_some());
        let result = (|| {
            let started = response?;
            started_id = started
                .get("session")
                .and_then(Value::as_u64)
                .and_then(|id| u32::try_from(id).ok());
            if let Some(session) = started_id {
                let owned = OwnedSession {
                    session,
                    viewer_addr: viewer,
                };
                self.ports
                    .core
                    .store
                    .set(&self.session_key(owned), serde_json::to_string(&owned)?)?;
            }
            let reply: Started = serde_json::from_value(started)?;
            let id = reply.session;
            let handoff = handoff?;
            handoff
                .0
                .peer()
                .ok_or_else(|| state("host did not prove UDP reachability"))?;
            let fps = reply.fps.unwrap_or(fps);
            self.quality_state = reply.quality_state.unwrap_or_else(|| "native".into());
            self.inputs.activate();
            self.events
                .send(ViewerEvent::StreamStarted {
                    session: reply.session,
                    width: reply.width.unwrap_or(width),
                    height: reply.height.unwrap_or(height),
                    fps,
                })
                .map_err(|_| state("viewer closed"))?;
            let live = MediaThread::spawn(
                handoff,
                self.inputs.clone(),
                fps,
                self.events.clone(),
                self.options.decoder.take(),
            );
            self.last_poll = Instant::now();
            self.live = Some((
                OwnedSession {
                    session: id,
                    viewer_addr: viewer,
                },
                live,
            ));
            Ok(())
        })();
        if let Err(err) = &result {
            self.inputs.stop();
            if (started_id.is_some() || proved) && !matches!(err, EngineError::Unauthorized) {
                let cleanup = self
                    .stop_owned(started_id, viewer)
                    .and_then(|()| match started_id {
                        Some(session) => self.forget(OwnedSession {
                            session,
                            viewer_addr: viewer,
                        }),
                        None => Ok(()),
                    });
                if let Err(cleanup) = cleanup {
                    self.unfinished_start = Some((started_id, viewer));
                    self.socket_lease = Some(socket);
                    return Err(state(&format!("{err}; start cleanup failed: {cleanup}")));
                }
            }
        } else {
            self.socket_lease = Some(socket);
        }
        result
    }
    fn stop_owned_once(&self, id: Option<u32>, viewer: SocketAddr) -> Result<(), EngineError> {
        self.stop_if_owned(self.status_request()?, id, viewer)
    }
    fn stop_if_owned(
        &self,
        status: Value,
        id: Option<u32>,
        viewer: SocketAddr,
    ) -> Result<(), EngineError> {
        let sessions = status["sessions"]
            .as_array()
            .ok_or_else(|| state("invalid session list"))?;
        for s in sessions {
            if id.is_some_and(|id| s["session"].as_u64() != Some(u64::from(id))) {
                continue;
            }
            let session = OwnedSession::deserialize(s)?;
            if session.viewer_addr == viewer {
                return self.stop_id(session.session);
            }
        }
        Ok(())
    }
    fn stop_owned(&self, id: Option<u32>, viewer: SocketAddr) -> Result<(), EngineError> {
        let mut errors = Vec::new();
        for attempt in 1..=3 {
            match self.stop_owned_once(id, viewer) {
                Ok(()) => {
                    if !errors.is_empty() {
                        self.report(Err(state(&errors.join("; "))));
                    }
                    return Ok(());
                }
                Err(e) => {
                    errors.push(format!("session cleanup attempt {attempt}: {e}"));
                    if matches!(e, EngineError::Unauthorized) || attempt == 3 {
                        break;
                    }
                    thread::sleep(Duration::from_millis(200));
                }
            }
        }
        Err(state(&errors.join("; ")))
    }
    fn active_key(&self) -> String {
        format!(
            "desktop.active.{}:{}",
            self.options.target.host, self.options.target.port
        )
    }
    fn session_key(&self, owned: OwnedSession) -> String {
        format!("{}:{}", self.active_key(), owned.viewer_addr)
    }
    fn forget(&self, owned: OwnedSession) -> Result<(), EngineError> {
        Ok(self.ports.core.store.delete(&self.session_key(owned))?)
    }
    fn status_request(&self) -> Result<Value, EngineError> {
        let origin = self.control.capture_request_context();
        match self.request("getStatus", None) {
            Err(EngineError::Control(e))
                if matches!(
                    e.kind,
                    ControlErrorKind::Transport | ControlErrorKind::Timeout
                ) =>
            {
                let cancel = CancelToken::new();
                let timer = cancel.clone();
                let (done, wait) = mpsc::channel::<()>();
                thread::spawn(move || {
                    if matches!(
                        wait.recv_timeout(RECONNECT_DEADLINE),
                        Err(mpsc::RecvTimeoutError::Timeout)
                    ) {
                        timer.cancel()
                    }
                });
                let result = self.control.reconnect_host(origin, Some(cancel));
                drop(done);
                result?;
                self.request("getStatus", None)
            }
            result => result,
        }
    }
    fn poll_input(&self, id: u32) -> Result<(), EngineError> {
        let result = self.status_request()?;
        if self.live.is_some() {
            if let Some(on) = result["sessions"]
                .as_array()
                .and_then(|a| a.iter().find(|v| v["session"] == id))
                .and_then(|v| v["inputEnabled"].as_bool())
            {
                self.inputs.status(on);
            }
        }
        Ok(())
    }
    fn stop_saved(&mut self) -> Result<(), EngineError> {
        if let Some((id, viewer)) = self.unfinished_start {
            self.stop_owned(id, viewer)?;
            if let Some(session) = id {
                self.forget(OwnedSession {
                    session,
                    viewer_addr: viewer,
                })?;
            }
            self.unfinished_start = None;
            self.socket_lease = None;
        }
        let _ = self.events.send(ViewerEvent::Terminated {
            reason: "stopped".into(),
        });
        Ok(())
    }
    fn recover_sessions(&self) -> Result<(), EngineError> {
        let cancel = CancelToken::new();
        let timer = cancel.clone();
        let control = self.control.clone();
        thread::scope(|scope| {
            let (done, wait) = mpsc::channel::<()>();
            scope.spawn(move || {
                if matches!(
                    wait.recv_timeout(RECONNECT_DEADLINE),
                    Err(mpsc::RecvTimeoutError::Timeout)
                ) {
                    timer.cancel();
                    if let Some(client) = control.control_client() {
                        client.close();
                    }
                }
            });
            let result = self.retry_recovery(&cancel);
            drop(done);
            result
        })
    }
    fn retry_recovery(&self, cancel: &Arc<CancelToken>) -> Result<(), EngineError> {
        let mut errors = Vec::new();
        for attempt in 1..=3 {
            let result = (|| {
                if self.control.control_client().is_none() {
                    self.control.reconnect_host(
                        self.control.capture_request_context(),
                        Some(cancel.clone()),
                    )?;
                }
                if cancel.is_cancelled() {
                    return Err(state("session recovery deadline exceeded"));
                }
                self.recover_once(cancel)
            })();
            match result {
                Ok(()) => return Ok(()),
                Err(e @ EngineError::Unauthorized) => return Err(e),
                Err(e) => errors.push(format!("session recovery attempt {attempt}: {e}")),
            }
            if cancel.is_cancelled() || (attempt < 3 && cancel.wait(200)) {
                errors.push("session recovery deadline exceeded".into());
                break;
            }
        }
        Err(state(&errors.join("; ")))
    }
    fn recover_once(&self, cancel: &CancelToken) -> Result<(), EngineError> {
        let status = self.request("getStatus", None)?;
        let sessions = status["sessions"]
            .as_array()
            .ok_or_else(|| state("invalid session list"))?;
        let legacy = self.active_key();
        let legacy_record = self
            .ports
            .core
            .store
            .get(&legacy)?
            .map(|s| serde_json::from_str::<OwnedSession>(&s))
            .transpose()?;
        let mut errors = Vec::new();
        for row in sessions {
            if cancel.is_cancelled() {
                return Err(state("session recovery deadline exceeded"));
            }
            match self.recover_record(row, &legacy, legacy_record) {
                Ok(()) => (),
                Err(e @ EngineError::Unauthorized) => return Err(e),
                Err(e) => errors.push(format!("recover session {}: {e}", row["session"])),
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(state(&errors.join("; ")))
        }
    }
    fn recover_record(
        &self,
        row: &Value,
        legacy: &str,
        legacy_record: Option<OwnedSession>,
    ) -> Result<(), EngineError> {
        let owned = OwnedSession::deserialize(row)?;
        let key = if legacy_record == Some(owned) {
            legacy.to_owned()
        } else {
            self.session_key(owned)
        };
        let saved = || -> Result<_, EngineError> {
            Ok(self
                .ports
                .core
                .store
                .get(&key)?
                .map(|s| serde_json::from_str::<OwnedSession>(&s))
                .transpose()?)
        };
        if saved()? != Some(owned) {
            return Ok(());
        }
        let _reservation = match UdpSocket::bind(owned.viewer_addr) {
            Ok(socket) => socket,
            Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => return Ok(()),
            Err(e) => return Err(e.into()),
        };
        if saved()? == Some(owned) {
            self.stop_if_owned(
                self.request("getStatus", None)?,
                Some(owned.session),
                owned.viewer_addr,
            )?;
            self.ports.core.store.delete(&key)?;
        }
        Ok(())
    }
    fn stop_id(&self, id: u32) -> Result<(), EngineError> {
        match self.request("stopStream", Some(&json!({"session":id}))) {
            Err(EngineError::Control(e)) if e.message.contains("no such session") => Ok(()),
            v => v.map(|_| ()),
        }
    }
    fn finish(&mut self) -> Result<(), EngineError> {
        self.finish_with(None)
    }
    fn finish_with(&mut self, override_reason: Option<EngineError>) -> Result<(), EngineError> {
        let Some((owned, live)) = self.live.take() else {
            return Ok(());
        };
        self.inputs.stop();
        let (reason, decoder) = live
            .thread
            .join()
            .unwrap_or_else(|_| ("media worker failed".into(), None));
        self.options.decoder = decoder;
        let result = (|| {
            if matches!(override_reason, Some(EngineError::Unauthorized)) {
                return Ok(());
            }
            self.stop_owned(Some(owned.session), owned.viewer_addr)?;
            self.forget(owned)
        })();
        if result.is_err() {
            self.unfinished_start = Some((Some(owned.session), owned.viewer_addr));
        } else {
            self.socket_lease = None;
        }
        let mut reason = override_reason.map_or(reason, |e| e.to_string());
        if let Err(e) = &result {
            reason.push_str(&format!("; session cleanup failed: {e}"));
        }
        let _ = self.events.send(ViewerEvent::Terminated { reason });
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linux_host_catalog_keeps_backend_source_and_optional_size() {
        let mut wire: Value = serde_json::from_str(include_str!(
            "../tests/fixtures/host-0.1.14-linux-catalog.json"
        ))
        .unwrap();
        let catalog = parse_catalog(wire.clone()).unwrap();
        assert_eq!(catalog.capture_backends[0].id, "wlrootsScreencopy");
        let display = &catalog.displays[0];
        assert_eq!(display.source_id.as_deref(), Some("linux:output:HDMI-A-3"));
        assert_eq!((display.width, display.height), (1920, 1080));
        let raw = wire.as_object_mut().unwrap();
        let backends = raw.remove("captureBackends").unwrap();
        raw.insert("capture_backends".into(), backends);
        let row = raw["displays"][0].as_object_mut().unwrap();
        let source = row.remove("sourceId").unwrap();
        row.insert("source_id".into(), source);
        row.remove("width");
        row.remove("height");
        let without_size = parse_catalog(wire).unwrap();
        assert_eq!(without_size.capture_backends, catalog.capture_backends);
        let row = &without_size.displays[0];
        assert_eq!(row.source_id, display.source_id);
        assert_eq!((row.width, row.height), (0, 0));
    }
}
