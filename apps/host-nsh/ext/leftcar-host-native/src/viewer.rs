use nsh_core::prelude::JsObject;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use viewer_app_core::control::transport::TcpTransport;
use viewer_app_core::pairing::{
    self, CorePorts, CredentialStore, PairingFlowOptions, RecentHostEntry, RecentHostsPort,
    StoreError,
};
use viewer_app_core::session::ControlSession;

/// A normalized host network endpoint.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct HostEndpointView {
    /// Hostname or IP address.
    pub host: String,
    /// Control plane TCP port.
    pub port: u16,
}

/// A parsed Leftcar pairing QR payload.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct QrPayloadView {
    /// Offer identifier.
    pub id: String,
    /// Offer secret.
    pub secret: String,
    /// Host Ed25519 public key (base64url).
    pub host_key: String,
    /// Primary host address.
    pub host: String,
    /// Control plane TCP port.
    pub port: u16,
    /// Optional Tailscale alias address.
    pub ts: Option<String>,
}

/// A saved remote computer in the built-in desktop viewer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsObject)]
pub struct SavedComputer {
    /// Display name of the computer.
    pub name: String,
    /// Hostname or IP address.
    pub host: String,
    /// Control plane TCP port.
    pub port: u16,
}

/// Result of completing a pairing handshake with a remote host.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct PairingOutcome {
    /// Target host address.
    pub host: String,
    /// Target control plane TCP port.
    pub port: u16,
    /// Whether a verified credential was stored.
    pub paired: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct ViewerStoreFile {
    #[serde(default)]
    kv: BTreeMap<String, String>,
    #[serde(default)]
    computers: Vec<SavedComputer>,
}

struct FileCredentialStore {
    path: PathBuf,
}

impl FileCredentialStore {
    fn new(dir: &Path) -> Self {
        Self {
            path: dir.join("viewer-store.json"),
        }
    }

    fn load(&self) -> Result<ViewerStoreFile, StoreError> {
        match fs::read_to_string(&self.path) {
            Ok(raw) => serde_json::from_str(&raw).map_err(|e| StoreError(e.to_string())),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                Ok(ViewerStoreFile::default())
            }
            Err(err) => Err(StoreError(err.to_string())),
        }
    }

    fn lock(&self) -> Result<fs::File, StoreError> {
        let acquire = || -> std::io::Result<fs::File> {
            fs::create_dir_all(self.path.parent().unwrap())?;
            let lock = fs::File::options()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .open(self.path.with_extension("lock"))?;
            lock.lock()?;
            Ok(lock)
        };
        acquire().map_err(|e| StoreError(e.to_string()))
    }

    fn save(&self, data: &ViewerStoreFile) -> Result<(), StoreError> {
        let replace = || -> std::io::Result<()> {
            let mut temp = tempfile::NamedTempFile::new_in(self.path.parent().unwrap())?;
            serde_json::to_writer(&mut temp, data)?;
            temp.as_file().sync_all()?;
            temp.persist(&self.path)?;
            Ok(())
        };
        replace().map_err(|e| StoreError(e.to_string()))
    }

    fn put(&self, key: &str, value: String) -> Result<(), StoreError> {
        let mut file = self.load()?;
        file.kv.insert(key.to_string(), value);
        self.save(&file)
    }
}

impl CredentialStore for FileCredentialStore {
    fn get(&self, key: &str) -> Result<Option<String>, StoreError> {
        Ok(self.load()?.kv.get(key).cloned())
    }

    fn set(&self, key: &str, value: String) -> Result<(), StoreError> {
        let _lock = self.lock()?;
        self.put(key, value)
    }

    fn delete(&self, key: &str) -> Result<(), StoreError> {
        let _lock = self.lock()?;
        let mut file = self.load()?;
        file.kv.remove(key);
        self.save(&file)
    }
}

impl RecentHostsPort for FileCredentialStore {
    fn entries(&self) -> Result<Vec<RecentHostEntry>, StoreError> {
        let raw = self.get(pairing::RECENT_HOSTS_KEY)?;
        pairing::parse_recent_hosts_strict(raw.as_deref())
    }

    fn persist_host_key(&self, host: &str, port: u16, host_key: &str) -> Result<(), StoreError> {
        let _lock = self.lock()?;
        let mut entries = self.entries()?;
        if let Some(item) = entries
            .iter_mut()
            .find(|e| e.host == host && e.port == port)
        {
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
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let json: Vec<serde_json::Value> = entries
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
        self.put(
            pairing::RECENT_HOSTS_KEY,
            serde_json::to_string(&json).map_err(|e| StoreError(e.to_string()))?,
        )
    }

    fn persist_alias(&self, host: &str, port: u16, alias: &str) -> Result<(), StoreError> {
        let _lock = self.lock()?;
        let mut entries = self.entries()?;
        if let Some(item) = entries
            .iter_mut()
            .find(|e| e.host == host && e.port == port)
            && !item.aliases.iter().any(|a| a == alias)
        {
            item.aliases.push(alias.to_string());
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let json: Vec<serde_json::Value> = entries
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
        self.put(
            pairing::RECENT_HOSTS_KEY,
            serde_json::to_string(&json).map_err(|e| StoreError(e.to_string()))?,
        )
    }
}

pub(crate) fn build_core_ports(data_dir: &Path) -> CorePorts {
    let store = Arc::new(FileCredentialStore::new(data_dir));
    let mut ports = CorePorts::new(Arc::new(TcpTransport), store.clone());
    ports.recent = store;
    ports.device_name = "Leftcar NSH Desktop".to_string();
    ports
}

pub fn list_saved_computers(data_dir: &Path) -> Result<Vec<SavedComputer>, String> {
    let store = FileCredentialStore::new(data_dir);
    store.load().map(|f| f.computers).map_err(|e| e.to_string())
}

pub fn save_computer_entry(
    data_dir: &Path,
    name: String,
    host: String,
    port: u16,
) -> Result<Vec<SavedComputer>, String> {
    let trimmed_host = host.trim().to_string();
    if trimmed_host.is_empty() {
        return Err("Host address cannot be empty".to_string());
    }
    let display_name = if name.trim().is_empty() {
        trimmed_host.clone()
    } else {
        name.trim().to_string()
    };
    let store = FileCredentialStore::new(data_dir);
    let _lock = store.lock().map_err(super::msg)?;
    let mut file = store.load().map_err(|e| e.to_string())?;
    file.computers
        .retain(|c| !(c.host == trimmed_host && c.port == port));
    file.computers.insert(
        0,
        SavedComputer {
            name: display_name,
            host: trimmed_host,
            port,
        },
    );
    store.save(&file).map_err(|e| e.to_string())?;
    Ok(file.computers)
}

pub fn remove_computer_entry(
    data_dir: &Path,
    host: &str,
    port: u16,
) -> Result<Vec<SavedComputer>, String> {
    let store = FileCredentialStore::new(data_dir);
    let _lock = store.lock().map_err(super::msg)?;
    let mut file = store.load().map_err(|e| e.to_string())?;
    file.computers
        .retain(|c| !(c.host == host && c.port == port));
    store.save(&file).map_err(|e| e.to_string())?;
    Ok(file.computers)
}

pub fn fetch_remote_catalog(data_dir: &Path, host: &str, port: u16) -> Result<String, String> {
    let ports = build_core_ports(data_dir);
    let session = ControlSession::new(ports);
    let selection = session.begin_host_selection();
    let cancel = viewer_app_core::pairing::CancelToken::new();
    let client = session
        .connect_host(host, port, Some(selection), Some(cancel))
        .map_err(|e| e.to_string())?;
    let result = client
        .request("getCatalog", None, None)
        .map_err(|e| e.to_string())
        .map(|val| val.to_string());
    session.disconnect_host(None);
    result
}

pub fn pair_remote_by_code(
    data_dir: &Path,
    host: &str,
    port: u16,
    code: &str,
) -> Result<PairingOutcome, String> {
    let ports = build_core_ports(data_dir);
    let options = PairingFlowOptions::default();
    pairing::pair_with_host_by_code(&ports, host, port, code, &options)
        .map_err(|e| e.to_string())?;
    Ok(PairingOutcome {
        host: host.to_string(),
        port,
        paired: true,
    })
}

pub fn pair_remote_by_qr(
    data_dir: &Path,
    raw_qr: &str,
    code: &str,
) -> Result<PairingOutcome, String> {
    let payload = pairing::parse_qr_payload(raw_qr)
        .ok_or_else(|| "Invalid Leftcar pairing QR payload".to_string())?;
    let ports = build_core_ports(data_dir);
    let options = PairingFlowOptions::default();
    pairing::pair_with_host(&ports, &payload, code, &options).map_err(|e| e.to_string())?;
    Ok(PairingOutcome {
        host: payload.host,
        port: payload.port,
        paired: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn concurrent_windows_keep_credentials_and_computers() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path();
        std::thread::scope(|scope| {
            for port in 7777..7785 {
                scope.spawn(move || {
                    let store = FileCredentialStore::new(path);
                    store.set(&port.to_string(), "session".into()).unwrap();
                    save_computer_entry(path, "test".into(), "studio.local".into(), port).unwrap();
                });
            }
        });
        let file = FileCredentialStore::new(path).load().unwrap();
        assert_eq!((file.kv.len(), file.computers.len()), (8, 8));
    }

    #[test]
    fn saves_lists_and_removes_computers() {
        let dir =
            std::env::temp_dir().join(format!("leftcar-nsh-viewer-store-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);

        let saved =
            save_computer_entry(&dir, "Studio Mac".into(), "192.168.1.25".into(), 7777).unwrap();
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].name, "Studio Mac");

        let listed = list_saved_computers(&dir).unwrap();
        assert_eq!(listed, saved);

        let after_remove = remove_computer_entry(&dir, "192.168.1.25", 7777).unwrap();
        assert!(after_remove.is_empty());

        let _ = fs::remove_dir_all(&dir);
    }
}
