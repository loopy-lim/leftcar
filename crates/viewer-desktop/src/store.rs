use crate::{EngineError, HostTarget};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    fs, io,
    ops::RangeInclusive,
    path::{Path, PathBuf},
    sync::Arc,
};
use viewer_app_core::{
    control::transport::TcpTransport,
    pairing::{
        parse_recent_hosts_strict, CorePorts, CredentialStore, RecentHostEntry, RecentHostsPort,
        StoreError, RECENT_HOSTS_KEY,
    },
};

const TARGET: &str = "desktop.lastTarget";

#[derive(Copy, Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(try_from = "[u16; 2]", into = "[u16; 2]")]
pub struct ViewerUdpPorts([u16; 2]);

impl Default for ViewerUdpPorts {
    fn default() -> Self {
        Self([5001, 5016])
    }
}

impl TryFrom<[u16; 2]> for ViewerUdpPorts {
    type Error = &'static str;

    fn try_from([first, last]: [u16; 2]) -> Result<Self, Self::Error> {
        if first < 1024 || last < first || last - first >= 64 {
            return Err("viewer UDP range must contain 1–64 ports between 1024 and 65535");
        }
        Ok(Self([first, last]))
    }
}

impl From<ViewerUdpPorts> for [u16; 2] {
    fn from(ports: ViewerUdpPorts) -> Self {
        ports.0
    }
}

impl ViewerUdpPorts {
    pub(crate) fn range(self) -> RangeInclusive<u16> {
        let [first, last] = self.0;
        first..=last
    }
}

pub struct EnginePorts {
    pub core: CorePorts,
    pub(crate) udp_ports: ViewerUdpPorts,
}

impl EnginePorts {
    pub fn open(dir: impl AsRef<Path>) -> Result<Self, EngineError> {
        let dir = dir.as_ref();
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.recursive(true).create(dir)?;
        let store = Arc::new(JsonStore(dir.to_owned()));
        let mut core = CorePorts::new(Arc::new(TcpTransport), store.clone());
        core.recent = store;
        core.device_name = "Leftcar desktop".into();
        Self::from_core(core)
    }
    pub fn from_core(core: CorePorts) -> Result<Self, EngineError> {
        for entry in core.recent.entries()? {
            if let Some(key) = entry.host_key {
                core.pins.register(&entry.host, entry.port, &key);
            }
        }
        Ok(Self {
            core,
            udp_ports: ViewerUdpPorts::default(),
        })
    }
    pub fn with_udp_ports(mut self, udp_ports: ViewerUdpPorts) -> Self {
        self.udp_ports = udp_ports;
        self
    }
    pub fn last_target(&self) -> Result<Option<HostTarget>, EngineError> {
        Ok(self
            .core
            .store
            .get(TARGET)?
            .map(|value| serde_json::from_str(&value))
            .transpose()?)
    }
    pub(crate) fn remember(&self, target: &HostTarget) -> Result<(), EngineError> {
        self.core
            .store
            .set(TARGET, serde_json::to_string(target)?)?;
        Ok(())
    }
}
struct JsonStore(PathBuf);
type Entries = BTreeMap<String, String>;
fn failure(e: impl std::fmt::Display) -> StoreError {
    StoreError::new(e.to_string())
}
fn private_options() -> fs::OpenOptions {
    let mut opts = fs::OpenOptions::new();
    opts.write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    opts
}
impl JsonStore {
    fn load(&self) -> Result<Entries, StoreError> {
        match fs::File::open(self.0.join("credentials.json")) {
            Ok(file) => serde_json::from_reader(file).map_err(failure),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Entries::new()),
            Err(e) => Err(failure(e)),
        }
    }
    fn update(
        &self,
        mutate: impl FnOnce(&mut Entries) -> Result<(), StoreError>,
    ) -> Result<(), StoreError> {
        let lock = private_options()
            .create(true)
            .truncate(false)
            .open(self.0.join("credentials.lock"))
            .map_err(failure)?;
        lock.lock().map_err(failure)?;
        let mut entries = self.load()?;
        mutate(&mut entries)?;
        let tmp = self
            .0
            .join(format!(".credentials-{:016x}", rand::random::<u64>()));
        let file = private_options()
            .create_new(true)
            .open(&tmp)
            .map_err(failure)?;
        let result = (|| {
            serde_json::to_writer(&file, &entries).map_err(failure)?;
            file.sync_all().map_err(failure)?;
            drop(file);
            fs::rename(&tmp, self.0.join("credentials.json")).map_err(failure)
        })();
        if result.is_err() {
            let _ = fs::remove_file(tmp);
        }
        result
    }
    fn update_recent(
        &self,
        host: &str,
        port: u16,
        edit: impl FnOnce(&mut Value),
    ) -> Result<(), StoreError> {
        self.update(|map| {
            let raw = map.get(RECENT_HOSTS_KEY).map(String::as_str);
            parse_recent_hosts_strict(raw)?;
            let mut entries: Vec<Value> =
                serde_json::from_str(raw.unwrap_or("[]")).map_err(failure)?;
            let mut entry = entries
                .iter()
                .position(|v| v["host"] == host && v["port"] == port)
                .map(|i| entries.remove(i))
                .unwrap_or_else(|| json!({"host":host,"port":port,"lastConnected":0,"aliases":[]}));
            edit(&mut entry);
            entries.insert(0, entry);
            entries.truncate(5);
            let raw = serde_json::to_string(&entries).map_err(failure)?;
            parse_recent_hosts_strict(Some(&raw))?;
            map.insert(RECENT_HOSTS_KEY.into(), raw);
            Ok(())
        })
    }
}
impl CredentialStore for JsonStore {
    fn get(&self, key: &str) -> Result<Option<String>, StoreError> {
        Ok(self.load()?.remove(key))
    }
    fn set(&self, key: &str, value: String) -> Result<(), StoreError> {
        self.update(|m| {
            m.insert(key.into(), value);
            Ok(())
        })
    }
    fn delete(&self, key: &str) -> Result<(), StoreError> {
        self.update(|m| {
            m.remove(key);
            Ok(())
        })
    }
}
impl RecentHostsPort for JsonStore {
    fn entries(&self) -> Result<Vec<RecentHostEntry>, StoreError> {
        parse_recent_hosts_strict(self.get(RECENT_HOSTS_KEY)?.as_deref())
    }
    fn persist_host_key(&self, host: &str, port: u16, key: &str) -> Result<(), StoreError> {
        self.update_recent(host, port, |e| e["hostKey"] = key.into())
    }
    fn persist_alias(&self, host: &str, port: u16, alias: &str) -> Result<(), StoreError> {
        self.update_recent(host, port, |e| {
            let mut a = e["aliases"].as_array().cloned().unwrap_or_default();
            a.retain(|v| v != alias);
            a.insert(0, alias.into());
            a.truncate(4);
            e["aliases"] = a.into();
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_the_desktop_udp_range_on_the_wire() {
        let default = ViewerUdpPorts::default();
        assert_eq!(default.range(), 5001..=5016);
        assert_eq!(serde_json::to_string(&default).unwrap(), "[5001,5016]");
        for invalid in ["[1023,1024]", "[5016,5001]", "[5001,5065]", "[65535,65536]"] {
            assert!(serde_json::from_str::<ViewerUdpPorts>(invalid).is_err());
        }
        for valid in ["[1024,1024]", "[5001,5064]", "[65535,65535]"] {
            let range = serde_json::from_str::<ViewerUdpPorts>(valid).unwrap();
            assert_eq!(serde_json::to_string(&range).unwrap(), valid);
        }
    }
}
