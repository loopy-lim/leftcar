//! Native Rust bridge for the NSH Leftcar desktop app.
//!
//! Connects the NSH TSX interface to `leftcar-hostd` over the authenticated
//! loopback panel protocol and reuses `viewer-app-core` for the built-in
//! desktop viewer.

mod decoder;
mod keys;
mod panel;
mod playback;
mod qr;
mod viewer;

use nsh_core::prelude::*;
use panel::{PanelPool, default_panel_files, discover_panel, start_hostd_sidecar};
use qr::{QrMatrix, encode_qr_matrix};
use std::path::PathBuf;
use viewer::{
    HostEndpointView, PairingOutcome, QrPayloadView, SavedComputer, fetch_remote_catalog,
    list_saved_computers, pair_remote_by_code, pair_remote_by_qr, remove_computer_entry,
    save_computer_entry,
};
use viewer_app_core::pairing;

static PANEL_POOL: PanelPool = PanelPool::new();

fn msg(error: impl std::fmt::Display) -> String {
    error.to_string()
}

/// What `leftcar-host-native` exports to TSX.
#[native_module("leftcar-host-native")]
fn native(registry: &mut Registry) {
    registry
        .module::<HostBridge>()
        .module::<ViewerBridge>()
        .register::<playback::RemotePicture>();
}

/// Discovered `leftcar-hostd` loopback panel endpoint.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct PanelEndpoint {
    /// Loopback TCP port of the panel listener.
    pub port: u16,
    /// Path to the panel port file.
    pub port_file: String,
    /// Path to the panel auth token file.
    pub token_file: String,
}

/// Static runtime information for the desktop host environment.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct HostRuntimeInfo {
    /// Operating system identifier (`macos`, `windows`, or `linux`).
    pub platform: String,
    /// Default path to the panel token file.
    pub token_file: String,
    /// Default path to the panel port file.
    pub port_file: String,
}

async fn run_blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    nsh_core::element::blocking(f)
        .await
        .map_err(|e| format!("Background task failed: {e}"))?
}

/// Bridge to the `leftcar-hostd` host service and QR encoder.
#[module]
pub struct HostBridge;

#[module]
impl HostBridge {
    /// Returns platform and default panel discovery file paths.
    pub fn runtime_info() -> HostRuntimeInfo {
        let (token_file, port_file) = default_panel_files();
        let platform = if cfg!(target_os = "macos") {
            "macos"
        } else if cfg!(target_os = "windows") {
            "windows"
        } else {
            "linux"
        };
        HostRuntimeInfo {
            platform: platform.to_string(),
            token_file: token_file.display().to_string(),
            port_file: port_file.display().to_string(),
        }
    }

    /// Discovers a running `leftcar-hostd` loopback panel endpoint.
    pub async fn discover() -> Result<PanelEndpoint, String> {
        run_blocking(|| {
            let (token_file, port_file) = default_panel_files();
            let found = discover_panel(&token_file, &port_file)?;
            Ok(PanelEndpoint {
                port: found.port,
                port_file: found.port_file.display().to_string(),
                token_file: found.token_file.display().to_string(),
            })
        })
        .await
    }

    /// Starts `leftcar-hostd` if not already running and waits for its panel listener.
    pub async fn start_sidecar(binary_path: Option<String>) -> Result<PanelEndpoint, String> {
        run_blocking(move || {
            let found = start_hostd_sidecar(binary_path.as_deref())?;
            Ok(PanelEndpoint {
                port: found.port,
                port_file: found.port_file.display().to_string(),
                token_file: found.token_file.display().to_string(),
            })
        })
        .await
    }

    /// Invokes a `leftcar-hostd` panel command and returns its JSON result string.
    pub async fn call(command: String, args_json: Option<String>) -> Result<String, String> {
        run_blocking(move || {
            let args = match args_json {
                Some(raw) if !raw.trim().is_empty() => serde_json::from_str(&raw)
                    .map_err(|error| format!("Invalid args JSON for {command}: {error}"))?,
                _ => serde_json::Value::Null,
            };
            PANEL_POOL.call(&command, args).map(|val| val.to_string())
        })
        .await
    }

    /// Encodes a pairing payload into a monochrome QR matrix.
    pub fn qr_matrix(payload: String) -> Result<QrMatrix, String> {
        encode_qr_matrix(&payload)
    }
}

fn app_data_dir() -> PathBuf {
    nsh_core::element::data_dir().unwrap_or_else(|| std::env::temp_dir().join("leftcar-host-nsh"))
}

/// Bridge for the built-in desktop viewer powered by `viewer-app-core`.
#[module]
pub struct ViewerBridge;

#[module]
impl ViewerBridge {
    /// Opens a viewer session for a source in the host's granted catalog.
    pub fn open_stream(
        host: String,
        port: u16,
        source_id: Option<String>,
        index: u32,
    ) -> Result<u32, String> {
        playback::open(app_data_dir(), host, port, source_id, index)
    }

    /// Returns playback dimensions, input permission and terminal errors.
    pub fn stream_state(id: u32) -> Result<playback::StreamState, String> {
        playback::state(id)
    }

    /// Requests host approval or releases remote control.
    pub fn stream_control(id: u32, enable: bool) -> Result<(), String> {
        playback::control(id, enable)
    }

    /// Forwards input only while host permission is active.
    pub fn stream_input(id: u32, event: String) -> Result<(), String> {
        playback::input(id, &event)
    }

    /// Ends this window's viewer session.
    pub fn close_stream(id: u32) {
        playback::close(id);
    }

    /// Looks for computers advertising Leftcar on the local network.
    pub async fn nearby() -> Result<Vec<SavedComputer>, String> {
        run_blocking(|| {
            use mdns_sd::{ServiceDaemon, ServiceEvent};
            use std::time::{Duration, Instant};
            const SERVICE: &str = "_leftcar._tcp.local.";
            let daemon = ServiceDaemon::new().map_err(msg)?;
            let result = daemon.browse(SERVICE).map_err(msg).map(|rx| {
                let mut found = std::collections::BTreeMap::new();
                let end = Instant::now() + Duration::from_secs(2);
                while Instant::now() < end {
                    match rx.recv_timeout(end.saturating_duration_since(Instant::now())) {
                        Ok(ServiceEvent::ServiceResolved(service)) => {
                            let Some(ip) = service
                                .get_addresses()
                                .iter()
                                .filter(|ip| ip.is_ipv4())
                                .min()
                            else {
                                continue;
                            };
                            let id = service.get_fullname();
                            found.insert(
                                id.to_owned(),
                                SavedComputer {
                                    name: id.trim_end_matches(SERVICE).trim_end_matches('.').into(),
                                    host: ip.to_string(),
                                    port: service.get_port(),
                                },
                            );
                        }
                        Ok(ServiceEvent::ServiceRemoved(_, id)) => {
                            found.remove(&id);
                        }
                        Err(_) => break,
                        _ => {}
                    }
                }
                found.into_values().collect()
            });
            let _ = daemon.shutdown();
            result
        })
        .await
    }

    /// Parses a user-entered `host` or `host:port` endpoint string.
    pub fn parse_endpoint(input: String) -> Result<HostEndpointView, String> {
        let parsed = pairing::parse_host_endpoint(&input)
            .ok_or_else(|| "Enter a valid computer address or IP.".to_string())?;
        Ok(HostEndpointView {
            host: parsed.host,
            port: parsed.port,
        })
    }

    /// Parses a Leftcar pairing QR payload string.
    pub fn parse_qr(raw: String) -> Result<QrPayloadView, String> {
        let parsed = pairing::parse_qr_payload(&raw)
            .ok_or_else(|| "Invalid Leftcar pairing link or QR payload.".to_string())?;
        Ok(QrPayloadView {
            id: parsed.id,
            secret: parsed.secret,
            host_key: parsed.host_key,
            host: parsed.host,
            port: parsed.port,
            ts: parsed.ts,
        })
    }

    /// Returns whether the given host address is on a trusted local or Tailscale network.
    pub fn is_trusted_host(host: String) -> bool {
        pairing::is_trusted_host(&host)
    }

    /// Lists computers saved for the built-in desktop viewer.
    pub async fn list_computers() -> Result<Vec<SavedComputer>, String> {
        let dir = app_data_dir();
        run_blocking(move || list_saved_computers(&dir)).await
    }

    /// Saves or updates a remote computer entry.
    pub async fn save_computer(
        name: String,
        host: String,
        port: u16,
    ) -> Result<Vec<SavedComputer>, String> {
        let dir = app_data_dir();
        run_blocking(move || save_computer_entry(&dir, name, host, port)).await
    }

    /// Removes a saved computer entry.
    pub async fn remove_computer(host: String, port: u16) -> Result<Vec<SavedComputer>, String> {
        let dir = app_data_dir();
        run_blocking(move || remove_computer_entry(&dir, &host, port)).await
    }

    /// Connects to a paired remote host over TCP and returns its display catalog JSON.
    pub async fn fetch_catalog(host: String, port: u16) -> Result<String, String> {
        let dir = app_data_dir();
        run_blocking(move || fetch_remote_catalog(&dir, &host, port)).await
    }

    /// Completes 6-digit code pairing with a remote host and stores the credential.
    pub async fn pair_by_code(
        host: String,
        port: u16,
        code: String,
    ) -> Result<PairingOutcome, String> {
        let dir = app_data_dir();
        run_blocking(move || pair_remote_by_code(&dir, &host, port, &code)).await
    }

    /// Completes QR-offer pairing with a remote host and stores the credential.
    pub async fn pair_by_qr(raw_qr: String, code: String) -> Result<PairingOutcome, String> {
        let dir = app_data_dir();
        run_blocking(move || pair_remote_by_qr(&dir, &raw_qr, &code)).await
    }
}
