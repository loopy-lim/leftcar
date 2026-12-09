use super::*;
use mdns_sd::{ServiceDaemon, ServiceEvent};
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};
use viewer_app_core::pairing;
use viewer_desktop::{PairingState, ViewerEvent};

#[derive(Default)]
pub struct Hub {
    pub(super) events: ViewerEvents,
    pair: Mutex<Option<Arc<DesktopViewerHandle>>>,
    catalogs: Mutex<Vec<Arc<DesktopViewerHandle>>>,
    closed: std::sync::atomic::AtomicBool,
}
impl Hub {
    pub fn close(&self) {
        self.closed.store(true, Ordering::Release);
        self.cancel();
        for h in self.catalogs.lock().unwrap().drain(..) {
            stop(h);
        }
    }
    pub fn cancel(&self) -> bool {
        if let Some(h) = self.pair.lock().unwrap().take() {
            stop(h);
            true
        } else {
            false
        }
    }
}
const COMPUTERS: &str = "desktop.computers";
static SAVED: Mutex<()> = Mutex::new(());
fn saved(core: &pairing::CorePorts) -> Result<Vec<Computer>, String> {
    serde_json::from_str(
        core.store
            .get(COMPUTERS)
            .map_err(msg)?
            .as_deref()
            .unwrap_or("[]"),
    )
    .map_err(msg)
}
fn remember(core: &pairing::CorePorts, c: &Computer, keep: bool) -> Result<(), String> {
    let _guard = SAVED.lock().unwrap();
    let mut all = saved(core)?;
    all.retain(|old| old.host != c.host || old.port != c.port);
    if keep {
        all.insert(0, c.clone());
    }
    core.store
        .set(COMPUTERS, serde_json::to_string(&all).map_err(msg)?)
        .map_err(msg)
}
#[derive(Serialize)]
struct ComputerRow {
    #[serde(flatten)]
    computer: Computer,
    aliases: Vec<String>,
}
fn grouped(computers: Vec<Computer>, pins: &pairing::HostKeyPins) -> Vec<ComputerRow> {
    let mut rows: Vec<ComputerRow> = Vec::new();
    let mut by_key: BTreeMap<String, usize> = BTreeMap::new();
    for c in computers {
        if let Some(key) = pins.get(&c.host, c.port) {
            if let Some(&i) = by_key.get(&key) {
                rows[i].aliases.push(format!("{}:{}", c.host, c.port));
                continue;
            }
            by_key.insert(key, rows.len());
        }
        rows.push(ComputerRow {
            computer: c,
            aliases: Vec::new(),
        });
    }
    rows
}
fn known_computers(core: &pairing::CorePorts) -> Result<Vec<Computer>, String> {
    let mut computers = saved(core)?;
    for entry in core
        .recent
        .entries()
        .map_err(msg)?
        .into_iter()
        .filter(|e| e.host_key.is_some())
    {
        let mut c = Computer {
            name: entry.name.unwrap_or_else(|| entry.host.clone()),
            host: entry.host,
            port: entry.port,
        };
        if let Some(name) = core.store.get(&c.name_key()).map_err(msg)? {
            c.name = name;
        }
        if !computers
            .iter()
            .any(|v| v.host == c.host && v.port == c.port)
        {
            computers.push(c);
        }
    }
    Ok(computers)
}
#[tauri::command]
pub fn viewer_computers(window: WebviewWindow) -> Result<Value, String> {
    hub(&window)?;
    let core = ports()?.core;
    Ok(json!({"computers":grouped(known_computers(&core)?,&core.pins)}))
}
#[tauri::command]
pub fn viewer_forget_computer(window: WebviewWindow, computer: Computer) -> Result<(), String> {
    hub(&window)?;
    let ports = ports()?;
    let core = &ports.core;
    let key = core.pins.get(&computer.host, computer.port);
    let mut endpoints = vec![computer];
    if let Some(key) = &key {
        endpoints.extend(
            known_computers(core)?
                .into_iter()
                .filter(|c| core.pins.get(&c.host, c.port).as_ref() == Some(key)),
        );
    }
    let last = ports.last_target().map_err(msg)?;
    if endpoints.iter().any(|c| Some(&c.target()) == last.as_ref()) {
        core.store.delete("desktop.lastTarget").map_err(msg)?;
    }
    let raw = core.store.get(pairing::RECENT_HOSTS_KEY).map_err(msg)?;
    let mut records: Vec<Value> =
        serde_json::from_str(raw.as_deref().unwrap_or("[]")).map_err(msg)?;
    for c in endpoints {
        records.retain(|r| r["host"] != c.host || r["port"] != c.port);
        pairing::clear_token(core, &c.target()).map_err(msg)?;
        remember(core, &c, false)?;
        core.store.delete(&c.name_key()).map_err(msg)?;
    }
    if let Some(key) = key {
        core.store
            .delete(&pairing::identity_token_key(&key))
            .map_err(msg)?;
    }
    core.store
        .set(
            pairing::RECENT_HOSTS_KEY,
            serde_json::to_string(&records).map_err(msg)?,
        )
        .map_err(msg)
}
#[tauri::command]
pub async fn viewer_discover(window: WebviewWindow, seconds: u32) -> Result<Value, String> {
    hub(&window)?;
    blocking(move || {
        const SERVICE: &str = "_leftcar._tcp.local.";
        let daemon = ServiceDaemon::new().map_err(msg)?;
        let result = (|| {
            let rx = daemon.browse(SERVICE).map_err(msg)?;
            let mut found = BTreeMap::new();
            let end = Instant::now() + Duration::from_secs(seconds.min(15) as u64);
            while Instant::now() < end {
                match rx.recv_timeout(end.saturating_duration_since(Instant::now())) {
                    Ok(ServiceEvent::ServiceResolved(s)) => {
                        if let Some(ip) = s
                            .get_addresses()
                            .iter()
                            .min_by_key(|ip| (!ip.is_ipv4(), **ip))
                        {
                            let id = s.get_fullname();
                            found.insert(
                                id.to_owned(),
                                Computer {
                                    name: id.trim_end_matches(SERVICE).trim_end_matches('.').into(),
                                    host: ip.to_string(),
                                    port: s.get_port(),
                                },
                            );
                        }
                    }
                    Ok(ServiceEvent::ServiceRemoved(_, key)) => {
                        found.remove(&key);
                    }
                    Err(_) => break,
                    _ => {}
                }
            }
            Ok(json!({"discovered":found.into_values().collect::<Vec<_>>() }))
        })();
        let _ = daemon.shutdown();
        result
    })
    .await
}
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Method {
    Code { code: String },
    Link { payload: String },
}
impl Method {
    fn command(self, computer: &Computer, device_name: String) -> Result<ViewerCommand, String> {
        match self {
            Self::Code { code }
                if computer.port > 0
                    && !computer.host.trim().is_empty()
                    && pairing::can_submit_pairing_code(&code, true, false) =>
            {
                Ok(ViewerCommand::PairByCode { code, device_name })
            }
            Self::Link { payload } if pairing::parse_qr_payload(&payload).is_some() => {
                Ok(ViewerCommand::PairWithQr { payload })
            }
            Self::Code { .. } => Err("invalid pairing code or endpoint".into()),
            Self::Link { .. } => Err("invalid pairing QR payload".into()),
        }
    }
}
#[tauri::command]
pub fn viewer_pair(
    window: WebviewWindow,
    computer: Computer,
    method: Method,
    device_name: String,
) -> Result<Value, String> {
    let hub = hub(&window)?;
    let begin = || -> Result<(), String> {
        let mut active = hub.pair.lock().unwrap();
        if hub.closed.load(Ordering::Acquire) {
            return Err("hub closed".into());
        }
        if active.is_some() {
            return Err("pairing already in progress".into());
        }
        let command = method.command(&computer, device_name.clone())?;
        let mut ports = ports()?;
        ports.core.device_name = device_name;
        let engine = Arc::new(DesktopViewer::start(
            EngineOptions {
                target: computer.target(),
                decoder: None,
            },
            ports,
        ));
        engine.send(command).map_err(msg)?;
        *active = Some(engine.clone());
        drop(active);
        let hub = hub.clone();
        let lease = window.state::<ViewerState>().engines.track();
        std::thread::spawn(move || {
            let _lease = lease;
            while let Ok(event) = engine.events.recv_timeout(Duration::from_secs(150)) {
                let mut slot = hub.pair.lock().unwrap();
                if !slot.as_ref().is_some_and(|h| Arc::ptr_eq(h, &engine)) {
                    return;
                }
                let event = match event {
                    ViewerEvent::Pairing(PairingState::Pending) => {
                        hub.events.send(json!({"kind":"pair","state":"pending"}));
                        continue;
                    }
                    ViewerEvent::Pairing(PairingState::Paired(t)) => {
                        let c = Computer {
                            name: if computer.name.is_empty() {
                                t.host.clone()
                            } else {
                                computer.name.clone()
                            },
                            host: t.host,
                            port: t.port,
                        };
                        match self::ports().and_then(|p| remember(&p.core, &c, true)) {
                            Ok(()) => json!({"kind":"pair","state":"paired","computer":c}),
                            Err(message) => {
                                json!({"kind":"pair","state":"failed","message":message})
                            }
                        }
                    }
                    ViewerEvent::Pairing(PairingState::Rejected) => {
                        json!({"kind":"pair","state":"rejected"})
                    }
                    ViewerEvent::Error(e) => {
                        json!({"kind":"pair","state":"failed","message":e.to_string()})
                    }
                    _ => continue,
                };
                slot.take();
                hub.events.send(event);
                return;
            }
            let mut slot = hub.pair.lock().unwrap();
            if slot.as_ref().is_some_and(|h| Arc::ptr_eq(h, &engine)) {
                slot.take();
                hub.events
                    .send(json!({"kind":"pair","state":"failed","message":"pairing timed out"}));
            }
        });
        Ok(())
    };
    Ok(match begin() {
        Ok(()) => json!({"state":"pending"}),
        Err(message) => json!({"state":"failed","message":message}),
    })
}
#[tauri::command]
pub fn viewer_cancel_pair(window: WebviewWindow) -> Result<(), String> {
    let hub = hub(&window)?;
    if hub.cancel() {
        hub.events
            .send(json!({"kind":"pair","state":"failed","message":"cancelled"}));
    }
    Ok(())
}
#[tauri::command]
pub async fn viewer_catalog(window: WebviewWindow, computer: Computer) -> Result<Value, String> {
    let hub = hub(&window)?;
    let lease = window.state::<ViewerState>().engines.track();
    blocking(move || {
        let _lease = lease;
        let engine = Arc::new(DesktopViewer::start(
            EngineOptions {
                target: computer.target(),
                decoder: None,
            },
            ports()?,
        ));
        {
            let mut active = hub.catalogs.lock().unwrap();
            if hub.closed.load(Ordering::Acquire) {
                return Err("hub closed".into());
            }
            active.push(engine.clone());
        }
        let result = (|| {
            engine.send(ViewerCommand::Connect).map_err(msg)?;
            loop {
                match engine
                    .events
                    .recv_timeout(Duration::from_secs(20))
                    .map_err(msg)?
                {
                    ViewerEvent::Catalog(c) => {
                        let displays: Vec<_> = c
                            .displays
                            .into_iter()
                            .filter_map(|d| {
                                Some(Display {
                                    source_id: d.source_id,
                                    index: d.index.try_into().ok()?,
                                    name: d.name,
                                    width: d.width.try_into().ok()?,
                                    height: d.height.try_into().ok()?,
                                })
                            })
                            .collect();
                        return Ok(
                            json!({"platform":c.platform,"decoder":null,"displays":displays}),
                        );
                    }
                    ViewerEvent::Error(e) => return Err(msg(e)),
                    _ => {}
                }
            }
        })();
        hub.catalogs
            .lock()
            .unwrap()
            .retain(|h| !Arc::ptr_eq(h, &engine));
        result
    })
    .await
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn alias_rows_require_a_shared_confirmed_pin() {
        let pins = pairing::HostKeyPins::new();
        let computers: Vec<_> = ["localhost", "127.0.0.2", "other", "fourth"]
            .into_iter()
            .map(|s| Computer {
                name: "Same".into(),
                host: s.into(),
                port: 1234,
            })
            .collect();
        for c in &computers[..2] {
            pins.register(&c.host, c.port, "same-paired-key");
        }
        let rows = grouped(computers, &pins);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].aliases, vec!["127.0.0.2:1234"]);
        assert!(rows[1].aliases.is_empty() && rows[2].aliases.is_empty());
    }
    #[test]
    fn code_and_link_are_discriminated() {
        let c = Computer {
            name: "desk".into(),
            host: "localhost".into(),
            port: 7777,
        };
        let parse = |v| {
            serde_json::from_value::<Method>(v)
                .unwrap()
                .command(&c, "viewer".into())
        };
        assert!(matches!(
            parse(json!({"kind":"code","code":"123456"})),
            Ok(ViewerCommand::PairByCode { .. })
        ));
        assert!(parse(json!({"kind":"code","code":"short"})).is_err());
        assert!(parse(json!({"kind":"link","payload":"invalid"})).is_err());
        assert!(
            serde_json::from_value::<Method>(json!({"kind":"code","payload":"123456"})).is_err()
        );
    }
}
