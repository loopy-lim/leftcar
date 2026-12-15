//! Native Rust control-plane module for the NSH Leftcar Viewer app.
//!
//! Directly links `crates/viewer-app-core` (encrypted ChaCha20-Poly1305 control
//! channel, QR parsing, pairing flows, credential storage) without JSI/C++
//! codegen. High-rate video decoding and 120/180Hz input remain in the native
//! Android `StreamActivity` + `native/android-viewer` layer via `nsh/host`.

mod stream;

use nsh_core::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use stream::{
    read_stream_stats, release_input_event, send_key_event, send_pointer_event, send_text_event,
    start_stream_session, stop_stream_session, StreamLaunchView, StreamStatsView,
};
use viewer_app_core::control::transport::TcpTransport;
use viewer_app_core::pairing::{
    self, CancelToken, CorePorts, CredentialStore, HostEndpoint, PairingFlowOptions,
    RecentHostEntry, RecentHostsPort, StoreError,
};
use viewer_app_core::session::ControlSession;

/// What `leftcar-viewer-native` exports to TSX.
#[native_module("leftcar-viewer-native")]
fn native(registry: &mut Registry) {
    registry.module::<ViewerCore>();
}

/// Registers the Android hardware-decoded video `SurfaceView` native component.
#[native_components(android)]
fn android_components(components: &nsh::Components) {
    stream::register_android_components(components);
}

/// Normalized host address and control port.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct HostEndpointView {
    /// Hostname or IP address.
    pub host: String,
    /// Control plane TCP port.
    pub port: u16,
}

/// Parsed Leftcar pairing QR payload.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct QrPayloadView {
    /// Offer identifier.
    pub id: String,
    /// Offer secret.
    pub secret: String,
    /// Host Ed25519 identity key (base64url).
    pub host_key: String,
    /// Primary host address.
    pub host: String,
    /// Control plane TCP port.
    pub port: u16,
    /// Optional Tailscale route alias.
    pub ts: Option<String>,
}

#[derive(Debug, Clone, JsObject)]
pub struct DiscoveredComputer {
    pub name: String,
    pub host: String,
    pub port: u16,
}

/// A saved computer remembered by the viewer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsObject)]
pub struct RecentHostView {
    /// Display name of the computer.
    pub name: String,
    /// Primary IP or hostname.
    pub host: String,
    /// Control plane TCP port.
    pub port: u16,
    /// Last connected timestamp (epoch ms).
    pub last_connected_ms: u64,
    /// Optional secondary route aliases (e.g. Tailscale).
    pub aliases: Vec<String>,
}

/// Result of completing a pairing flow.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct PairingResultView {
    /// Target host address.
    pub host: String,
    /// Target control port.
    pub port: u16,
    /// Whether pairing succeeded and the credential was stored.
    pub paired: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct StoreFile {
    #[serde(default)]
    kv: BTreeMap<String, String>,
    #[serde(default)]
    recent: Vec<RecentHostView>,
}

struct FileStore {
    path: PathBuf,
}

impl FileStore {
    fn new(dir: &Path) -> Self {
        Self {
            path: dir.join("viewer-nsh-store.json"),
        }
    }

    fn load(&self) -> Result<StoreFile, StoreError> {
        match fs::read_to_string(&self.path) {
            Ok(raw) => serde_json::from_str(&raw).map_err(|e| StoreError(e.to_string())),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(StoreFile::default()),
            Err(err) => Err(StoreError(err.to_string())),
        }
    }

    fn save(&self, file: &StoreFile) -> Result<(), StoreError> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|e| StoreError(e.to_string()))?;
        }
        let body = serde_json::to_string_pretty(file).map_err(|e| StoreError(e.to_string()))?;
        fs::write(&self.path, body).map_err(|e| StoreError(e.to_string()))
    }
}

impl CredentialStore for FileStore {
    fn get(&self, key: &str) -> Result<Option<String>, StoreError> {
        Ok(self.load()?.kv.get(key).cloned())
    }

    fn set(&self, key: &str, value: String) -> Result<(), StoreError> {
        let mut file = self.load()?;
        file.kv.insert(key.to_string(), value);
        self.save(&file)
    }

    fn delete(&self, key: &str) -> Result<(), StoreError> {
        let mut file = self.load()?;
        file.kv.remove(key);
        self.save(&file)
    }
}

impl RecentHostsPort for FileStore {
    fn entries(&self) -> Result<Vec<RecentHostEntry>, StoreError> {
        let raw = self.get(pairing::RECENT_HOSTS_KEY)?;
        pairing::parse_recent_hosts_strict(raw.as_deref())
    }

    fn persist_host_key(&self, host: &str, port: u16, host_key: &str) -> Result<(), StoreError> {
        let mut entries = self.entries().unwrap_or_default();
        if let Some(item) = entries.iter_mut().find(|e| e.host == host && e.port == port) {
            item.host_key = Some(host_key.to_string());
        } else {
            entries.push(RecentHostEntry {
                host: host.to_string(),
                port,
                name: None,
                host_key: Some(host_key.to_string()),
                aliases: Vec::new(),
            });
        }
        let now = now_ms();
        let encoded: Vec<serde_json::Value> = entries
            .into_iter()
            .map(|e| {
                serde_json::json!({
                    "host": e.host,
                    "port": e.port,
                    "name": e.name,
                    "lastConnected": now,
                    "hostKey": e.host_key,
                    "aliases": e.aliases,
                })
            })
            .collect();
        self.set(
            pairing::RECENT_HOSTS_KEY,
            serde_json::to_string(&encoded).map_err(|e| StoreError(e.to_string()))?,
        )
    }

    fn persist_alias(&self, host: &str, port: u16, alias: &str) -> Result<(), StoreError> {
        let mut entries = self.entries().unwrap_or_default();
        if let Some(item) = entries.iter_mut().find(|e| e.host == host && e.port == port)
            && !item.aliases.iter().any(|a| a == alias)
        {
            item.aliases.push(alias.to_string());
        }
        let now = now_ms();
        let encoded: Vec<serde_json::Value> = entries
            .into_iter()
            .map(|e| {
                serde_json::json!({
                    "host": e.host,
                    "port": e.port,
                    "name": e.name,
                    "lastConnected": now,
                    "hostKey": e.host_key,
                    "aliases": e.aliases,
                })
            })
            .collect();
        self.set(
            pairing::RECENT_HOSTS_KEY,
            serde_json::to_string(&encoded).map_err(|e| StoreError(e.to_string()))?,
        )
    }
}

pub(crate) fn build_ports(dir: &Path) -> CorePorts {
    let store = Arc::new(FileStore::new(dir));
    let mut ports = CorePorts::new(Arc::new(TcpTransport), store.clone());
    ports.recent = store;
    ports.device_name = "Leftcar Viewer".to_string();
    ports
}

fn data_dir() -> PathBuf {
    nsh_core::element::data_dir()
        .unwrap_or_else(|| std::env::temp_dir().join("leftcar-viewer-nsh"))
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

async fn run_blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    nsh_core::element::blocking(f)
        .await
        .map_err(|e| format!("Background task failed: {e}"))?
}

fn save_recent_in(
    dir: &Path,
    name: String,
    host: String,
    port: u16,
    alias: Option<String>,
) -> Result<Vec<RecentHostView>, String> {
    let trimmed_host = host.trim().to_string();
    if trimmed_host.is_empty() {
        return Err("Host address cannot be empty".to_string());
    }
    let store = FileStore::new(dir);
    let mut file = store.load().map_err(|e| e.to_string())?;
    let mut aliases = file
        .recent
        .iter()
        .find(|h| h.host == trimmed_host && h.port == port)
        .map(|h| h.aliases.clone())
        .unwrap_or_default();
    if let Some(a) = alias
        && !a.trim().is_empty()
        && !aliases.iter().any(|x| x == a.trim())
    {
        aliases.push(a.trim().to_string());
    }
    file.recent
        .retain(|h| !(h.host == trimmed_host && h.port == port));
    file.recent.insert(
        0,
        RecentHostView {
            name: if name.trim().is_empty() {
                trimmed_host.clone()
            } else {
                name.trim().to_string()
            },
            host: trimmed_host,
            port,
            last_connected_ms: now_ms(),
            aliases,
        },
    );
    store.save(&file).map_err(|e| e.to_string())?;
    Ok(file.recent)
}

/// Pure-Rust Leftcar viewer control plane, pairing, and credential module.
#[module]
pub struct ViewerCore;

#[module]
impl ViewerCore {
    /// Parses a `host` or `host:port` string into a normalized endpoint.
    pub fn parse_endpoint(input: String) -> Result<HostEndpointView, String> {
        let ep = pairing::parse_host_endpoint(&input)
            .ok_or_else(|| "Enter a valid computer address or IP.".to_string())?;
        Ok(HostEndpointView {
            host: ep.host,
            port: ep.port,
        })
    }

    /// Formats a host and port into canonical display form.
    pub fn format_endpoint(host: String, port: u16) -> String {
        pairing::format_host_endpoint(&host, port)
    }

    /// Parses a Leftcar QR payload string.
    pub fn parse_qr(raw: String) -> Result<QrPayloadView, String> {
        let qr = pairing::parse_qr_payload(&raw)
            .ok_or_else(|| "Invalid Leftcar QR payload.".to_string())?;
        Ok(QrPayloadView {
            id: qr.id,
            secret: qr.secret,
            host_key: qr.host_key,
            host: qr.host,
            port: qr.port,
            ts: qr.ts,
        })
    }

    /// Checks whether a host address belongs to a trusted LAN, loopback, or Tailscale range.
    pub fn is_trusted_host(host: String) -> bool {
        pairing::is_trusted_host(&host)
    }

    /// Checks whether a 6-digit pairing code is ready to submit.
    pub fn can_submit_code(code: String, has_host: bool, busy: bool) -> bool {
        pairing::can_submit_pairing_code(&code, has_host, busy)
    }

    /// Returns one snapshot after a two-second local discovery window.
    pub async fn nearby() -> Result<Vec<DiscoveredComputer>, String> {
        run_blocking(|| {
            Ok(viewer_discovery::nearby()?
                .into_iter()
                .map(|item| DiscoveredComputer {
                    name: item.name,
                    host: item.host,
                    port: item.port,
                })
                .collect())
        })
        .await
    }

    /// Lists saved/recent computers.
    pub async fn list_recent_hosts() -> Result<Vec<RecentHostView>, String> {
        let dir = data_dir();
        run_blocking(move || {
            FileStore::new(&dir)
                .load()
                .map(|f| f.recent)
                .map_err(|e| e.to_string())
        })
        .await
    }

    /// Saves or updates a recent computer entry.
    pub async fn save_recent_host(
        name: String,
        host: String,
        port: u16,
        alias: Option<String>,
    ) -> Result<Vec<RecentHostView>, String> {
        let dir = data_dir();
        run_blocking(move || save_recent_in(&dir, name, host, port, alias)).await
    }

    /// Removes one saved computer and clears its stored credential.
    pub async fn remove_recent_host(
        host: String,
        port: u16,
    ) -> Result<Vec<RecentHostView>, String> {
        let dir = data_dir();
        run_blocking(move || {
            let store = FileStore::new(&dir);
            let mut file = store.load().map_err(|e| e.to_string())?;
            file.recent.retain(|h| !(h.host == host && h.port == port));
            store.save(&file).map_err(|e| e.to_string())?;
            let ports = build_ports(&dir);
            let _ = pairing::clear_token(
                &ports,
                &HostEndpoint {
                    host,
                    port,
                },
            );
            Ok(file.recent)
        })
        .await
    }

    /// Clears all saved computers.
    pub async fn clear_recent_hosts() -> Result<(), String> {
        let dir = data_dir();
        run_blocking(move || {
            let store = FileStore::new(&dir);
            let mut file = store.load().map_err(|e| e.to_string())?;
            file.recent.clear();
            store.save(&file).map_err(|e| e.to_string())
        })
        .await
    }

    /// Returns whether a pairing credential exists for the given host.
    pub async fn has_stored_credential(host: String, port: u16) -> Result<bool, String> {
        let dir = data_dir();
        run_blocking(move || {
            let ports = build_ports(&dir);
            let token = pairing::get_stored_token(&ports, &HostEndpoint { host, port })
                .map_err(|e| e.to_string())?;
            Ok(token.is_some())
        })
        .await
    }

    /// Clears the stored pairing credential for a host.
    pub async fn clear_credential(host: String, port: u16) -> Result<(), String> {
        let dir = data_dir();
        run_blocking(move || {
            let ports = build_ports(&dir);
            pairing::clear_token(&ports, &HostEndpoint { host, port })
                .map_err(|e| e.to_string())
        })
        .await
    }

    /// Completes 6-digit code pairing against a host endpoint.
    pub async fn pair_by_code(
        host: String,
        port: u16,
        code: String,
    ) -> Result<PairingResultView, String> {
        let dir = data_dir();
        run_blocking(move || {
            let ports = build_ports(&dir);
            let options = PairingFlowOptions::default();
            pairing::pair_with_host_by_code(&ports, &host, port, &code, &options)
                .map_err(|e| e.to_string())?;
            Ok(PairingResultView {
                host,
                port,
                paired: true,
            })
        })
        .await
    }

    /// Completes QR-offer pairing against the QR payload's host.
    pub async fn pair_by_qr(raw_qr: String, code: String) -> Result<PairingResultView, String> {
        let dir = data_dir();
        run_blocking(move || {
            let qr = pairing::parse_qr_payload(&raw_qr)
                .ok_or_else(|| "Invalid Leftcar QR payload.".to_string())?;
            let ports = build_ports(&dir);
            let options = PairingFlowOptions::default();
            pairing::pair_with_host(&ports, &qr, &code, &options).map_err(|e| e.to_string())?;
            Ok(PairingResultView {
                host: qr.host,
                port: qr.port,
                paired: true,
            })
        })
        .await
    }

    /// Executes an encrypted control-plane command against a paired host and returns JSON.
    pub async fn request_control(
        host: String,
        port: u16,
        command: String,
        args_json: Option<String>,
    ) -> Result<String, String> {
        let dir = data_dir();
        run_blocking(move || {
            let args = match args_json {
                Some(raw) if !raw.trim().is_empty() => Some(
                    serde_json::from_str::<serde_json::Value>(&raw)
                        .map_err(|e| format!("Invalid args JSON for {command}: {e}"))?,
                ),
                _ => None,
            };
            let ports = build_ports(&dir);
            let session = ControlSession::new(ports);
            let selection = session.begin_host_selection();
            let cancel = CancelToken::new();
            let client = session
                .connect_host(&host, port, Some(selection), Some(cancel))
                .map_err(|e| e.to_string())?;
            let result = client
                .request(&command, args.as_ref(), None)
                .map_err(|e| e.to_string())
                .map(|val| val.to_string());
            session.disconnect_host(None);
            result
        })
        .await
    }

    /// Prepares the local encrypted UDP media receiver and sends `startStream` to the host.
    #[allow(clippy::too_many_arguments)]
    pub async fn start_stream(
        host: String,
        control_port: u16,
        source_id: Option<String>,
        source_index: u32,
        width: u32,
        height: u32,
        fps: u32,
        capture_backend: Option<String>,
    ) -> Result<StreamLaunchView, String> {
        let dir = data_dir();
        run_blocking(move || {
            start_stream_session(
                &dir,
                &host,
                control_port,
                source_id,
                source_index,
                width,
                height,
                fps,
                capture_backend,
            )
        })
        .await
    }

    /// Detaches the native surface renderer and asks the host to stop the stream session.
    pub async fn stop_stream(
        host: String,
        control_port: u16,
        session_id: u32,
        instance_id: String,
    ) -> Result<(), String> {
        let dir = data_dir();
        run_blocking(move || {
            stop_stream_session(&dir, &host, control_port, session_id, &instance_id)
        })
        .await
    }

    /// Sends a normalized pointer move, button, or scroll event over the encrypted input plane.
    #[allow(clippy::too_many_arguments)]
    pub fn send_pointer(
        instance_id: String,
        action: u32,
        x: f64,
        y: f64,
        buttons: u32,
        action_button: u32,
        hscroll: f64,
        vscroll: f64,
    ) -> i32 {
        send_pointer_event(
            &instance_id,
            action,
            x as f32,
            y as f32,
            buttons,
            action_button,
            hscroll as f32,
            vscroll as f32,
        )
    }

    /// Sends an Android KeyEvent key transition over the encrypted input plane.
    pub fn send_key(
        instance_id: String,
        key_code: u32,
        scan_code: u32,
        meta_state: u32,
        down: bool,
        repeat: u32,
    ) -> i32 {
        send_key_event(&instance_id, key_code, scan_code, meta_state, down, repeat)
    }

    /// Sends committed UTF-8 text over the encrypted input plane.
    pub fn send_text(instance_id: String, text: String) -> i32 {
        send_text_event(&instance_id, &text)
    }

    /// Releases all held remote mouse buttons and keyboard keys.
    pub fn release_input(instance_id: String) -> i32 {
        release_input_event(&instance_id)
    }

    /// Reads live native decoder frame counts and remote input status.
    pub fn stream_stats(instance_id: String) -> StreamStatsView {
        read_stream_stats(&instance_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_endpoints_and_checks_trust() {
        let parsed = pairing::parse_host_endpoint("192.168.1.42").unwrap();
        assert_eq!(parsed.host, "192.168.1.42");
        assert_eq!(parsed.port, 7777);
        assert!(pairing::is_trusted_host(&parsed.host));
        assert!(!pairing::is_trusted_host("224.0.0.1"));
        assert!(!pairing::is_trusted_host("evil.example.com"));
    }

    #[test]
    fn persists_recent_hosts_and_aliases() {
        let dir = std::env::temp_dir().join(format!(
            "leftcar-viewer-nsh-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);

        let saved = save_recent_in(
            &dir,
            "Work Mac".into(),
            "192.168.0.15".into(),
            7777,
            Some("100.64.0.15".into()),
        )
        .unwrap();
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].aliases, vec!["100.64.0.15".to_string()]);

        let loaded = FileStore::new(&dir).load().unwrap();
        assert_eq!(loaded.recent.len(), 1);
        assert_eq!(loaded.recent[0].name, "Work Mac");

        let store = FileStore::new(&dir);
        let key = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";
        store.persist_host_key("192.168.0.15", 7777, key).unwrap();
        let entries = store.entries().unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].host_key.as_deref(), Some(key));

        let _ = fs::remove_dir_all(&dir);
    }
}
