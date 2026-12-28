use super::{layout::StoredLayout, msg};
use crate::state_profile::StateProfile;
use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

fn metadata(path: &Path) -> io::Result<Option<fs::Metadata>> {
    match fs::symlink_metadata(path) {
        Ok(m) => Ok(Some(m)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}
fn regular(m: &fs::Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if m.nlink() != 1 {
            return false;
        }
    }
    m.is_file()
}
fn valid(file: fs::File, name: &str) -> bool {
    if name == "windows.json" {
        serde_json::from_reader::<_, BTreeMap<String, StoredLayout>>(file).is_ok()
    } else {
        let Ok(entries) = serde_json::from_reader::<_, BTreeMap<String, String>>(file) else {
            return false;
        };
        valid_credentials(&entries)
    }
}

fn valid_credentials(entries: &BTreeMap<String, String>) -> bool {
    use viewer_app_core::pairing::{parse_recent_hosts_strict, RECENT_HOSTS_KEY};
    parse_recent_hosts_strict(entries.get(RECENT_HOSTS_KEY).map(String::as_str)).is_ok()
        && entries
            .get("desktop.lastTarget")
            .is_none_or(|v| serde_json::from_str::<super::HostTarget>(v).is_ok())
}
#[derive(serde::Deserialize)]
struct LegacyStore {
    #[serde(default)]
    kv: BTreeMap<String, String>,
    #[serde(default, alias = "recent")]
    computers: Vec<super::Computer>,
}
fn merge_store(entries: &mut BTreeMap<String, String>, mut old: LegacyStore) -> io::Result<()> {
    use viewer_app_core::pairing::{parse_recent_hosts_strict, RECENT_HOSTS_KEY};
    let computers = "desktop.computers";
    let mut saved: Vec<super::Computer> =
        serde_json::from_str(entries.get(computers).map(String::as_str).unwrap_or("[]"))?;
    if let Some(raw) = old.kv.remove(computers) {
        old.computers
            .extend(serde_json::from_str::<Vec<super::Computer>>(&raw)?);
    }
    for pc in old.computers {
        if !saved
            .iter()
            .any(|p| p.host.eq_ignore_ascii_case(&pc.host) && p.port == pc.port)
        {
            saved.push(pc);
        }
    }
    let current = entries
        .get(RECENT_HOSTS_KEY)
        .map(String::as_str)
        .unwrap_or("[]");
    let mut recent: Vec<serde_json::Value> = serde_json::from_str(current)?;
    if let Some(raw) = old.kv.remove(RECENT_HOSTS_KEY) {
        let parsed = parse_recent_hosts_strict(Some(&raw)).map_err(io::Error::other)?;
        for (host, value) in parsed
            .into_iter()
            .zip(serde_json::from_str::<Vec<serde_json::Value>>(&raw)?)
        {
            let known = recent.iter().any(|v| {
                v["port"] == host.port
                    && v["host"]
                        .as_str()
                        .is_some_and(|h| h.eq_ignore_ascii_case(&host.host))
            });
            if !known && recent.len() < 5 {
                recent.push(value);
            }
        }
    }
    if !saved.is_empty() {
        entries.insert(computers.into(), serde_json::to_string(&saved)?);
    }
    if !recent.is_empty() {
        entries.insert(RECENT_HOSTS_KEY.into(), serde_json::to_string(&recent)?);
    }
    for (key, value) in old.kv {
        entries.entry(key).or_insert(value);
    }
    Ok(())
}

fn import_store(dir: &Path, data: &Path) -> io::Result<()> {
    let dest = dir.join("credentials.json");
    let marker = dir.join(".viewer-store-checked");
    let lock_path = dir.join("credentials.lock");
    if metadata(&lock_path)?.is_some_and(|m| !regular(&m)) {
        return Err(io::Error::other("invalid viewer credentials lock"));
    }
    let lock = fs::File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(lock_path)?;
    lock.lock()?;
    if metadata(&marker)?.is_some() {
        return Ok(());
    }
    let mut entries = match metadata(&dest)? {
        Some(m) if regular(&m) => serde_json::from_reader(fs::File::open(&dest)?)?,
        Some(_) => return Err(io::Error::other("invalid viewer credentials")),
        None => BTreeMap::new(),
    };
    if !entries.is_empty() {
        fs::File::create_new(marker)?;
        return Ok(());
    }
    for (id, name) in [
        ("dev.leftcar.host", "viewer-store.json"),
        ("dev.leftcar.viewer", "viewer-nsh-store.json"),
    ] {
        let source = data.join(id);
        let path = source.join(name);
        if !metadata(&source)?.is_some_and(|m| m.is_dir())
            || !metadata(&path)?.is_some_and(|m| regular(&m))
        {
            continue;
        }
        let Ok(old) = serde_json::from_reader::<_, LegacyStore>(fs::File::open(path)?) else {
            continue;
        };
        let mut merged = entries.clone();
        if merge_store(&mut merged, old).is_ok() && valid_credentials(&merged) {
            entries = merged;
        }
    }
    if !entries.is_empty() {
        let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer(&mut tmp, &entries)?;
        tmp.as_file().sync_all()?;
        tmp.persist(&dest).map_err(|e| e.error)?;
    }
    match fs::File::create_new(marker) {
        Ok(_) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(()),
        Err(e) => Err(e),
    }
}
fn migrate(dir: &Path, data: &Path) -> io::Result<()> {
    let marker = dir.join(".legacy-checked");
    if metadata(&marker)?.is_some() {
        return Ok(());
    }
    if metadata(&dir.join("credentials.json"))?.is_none() {
        let legacy = data.join("leftcar-viewer");
        if metadata(&legacy)?.is_some_and(|m| m.is_dir()) {
            for name in ["windows.json", "credentials.json"] {
                let src = legacy.join(name);
                let dest = dir.join(name);
                if metadata(&dest)?.is_some() {
                    continue;
                }
                let Some(m) = metadata(&src)? else { continue };
                if !regular(&m) || !valid(fs::File::open(&src)?, name) {
                    eprintln!("Leftcar viewer migration: skipped invalid legacy {name}");
                    continue;
                }
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    fs::set_permissions(&src, fs::Permissions::from_mode(0o600))?;
                }
                match fs::hard_link(&src, &dest) {
                    Ok(()) => fs::remove_file(&src)?,
                    Err(e) if e.kind() == io::ErrorKind::AlreadyExists => (),
                    Err(e) => return Err(e),
                }
            }
        }
    }
    let mut options = fs::OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    match options.open(marker) {
        Ok(_) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(()),
        Err(e) => Err(e),
    }
}
pub(super) fn prepare(profile: &StateProfile, data: Option<&Path>) -> Result<PathBuf, String> {
    let dir = profile.file("viewer").ok_or("no viewer data directory")?;
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.recursive(true).create(&dir).map_err(msg)?;
    if !fs::symlink_metadata(&dir).map_err(msg)?.is_dir() {
        return Err("invalid viewer directory".into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).map_err(msg)?;
    }
    if profile.is_benchmark() {
        for name in ["credentials.json", "credentials.lock", "windows.json"] {
            if metadata(&dir.join(name))
                .map_err(msg)?
                .is_some_and(|m| !regular(&m))
            {
                return Err(format!("invalid benchmark viewer {name}"));
            }
        }
    } else {
        let data = data.ok_or("no data directory")?;
        import_store(&dir, data).map_err(msg)?;
        migrate(&dir, data).map_err(msg)?;
    }
    Ok(dir)
}

#[cfg(test)]
mod tests {
    use super::super::Layout;
    use super::*;
    #[test]
    fn empty_destination_merges_both_stores_without_replacing_existing_tokens() {
        use viewer_app_core::pairing::RECENT_HOSTS_KEY;
        let root = tempfile::tempdir().unwrap();
        let data = root.path();
        let profile = StateProfile::resolve(None, None, Some(data)).unwrap();
        let dir = profile.file("viewer").unwrap();
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("credentials.json"), "{}").unwrap();
        for (id, file, host) in [
            ("dev.leftcar.host", "viewer-store.json", "first"),
            ("dev.leftcar.viewer", "viewer-nsh-store.json", "second"),
        ] {
            let source = data.join(id);
            fs::create_dir_all(&source).unwrap();
            let recent = serde_json::json!([{"host":host,"port":7777,"lastConnected":123}]);
            let store = serde_json::json!({
                "kv": {"shared":host, (RECENT_HOSTS_KEY): recent.to_string(), (host):"token"},
                "computers":[{"host":host,"port":7777,"name":host}]
            });
            fs::write(source.join(file), store.to_string()).unwrap();
        }
        prepare(&profile, Some(data)).unwrap();
        let map: BTreeMap<String, String> =
            serde_json::from_slice(&fs::read(dir.join("credentials.json")).unwrap()).unwrap();
        assert_eq!(map["shared"], "first");
        assert_eq!(map["second"], "token");
        for key in [RECENT_HOSTS_KEY, "desktop.computers"] {
            assert_eq!(
                serde_json::from_str::<Vec<serde_json::Value>>(&map[key])
                    .unwrap()
                    .len(),
                2
            );
        }
    }

    #[test]
    fn nested_credentials_and_saved_computers_survive_upgrade_once() {
        let root = tempfile::tempdir().unwrap();
        let data = root.path();
        let src = data.join("dev.leftcar.host");
        fs::create_dir(&src).unwrap();
        use viewer_app_core::pairing::{identity_token_key, RECENT_HOSTS_KEY};
        let key = "A".repeat(43);
        let token = identity_token_key(&key);
        let recent = serde_json::json!([{"host":"example","port":7777,"lastConnected":123,"hostKey":key,"aliases":["studio"]}]);
        let fixture = serde_json::json!({
            "kv":{(token.clone()):"opaque",(RECENT_HOSTS_KEY):recent.to_string(),"desktop.computerName.example:7777":"Work"},
            "computers":[{"host":"example","port":7777,"name":"Work"}]
        }).to_string();
        fs::write(src.join("viewer-store.json"), &fixture).unwrap();
        let profile = StateProfile::resolve(None, None, Some(data)).unwrap();
        let dir = prepare(&profile, Some(data)).unwrap();
        let dest = dir.join("credentials.json");
        let entries: BTreeMap<String, String> =
            serde_json::from_slice(&fs::read(&dest).unwrap()).unwrap();
        let core = viewer_desktop::EnginePorts::open(&dir).unwrap().core;
        assert_eq!(core.pins.get("example", 7777), Some(key));
        assert_eq!(core.store.get(&token).unwrap().as_deref(), Some("opaque"));
        assert_eq!(core.recent.entries().unwrap()[0].aliases, ["studio"]);
        assert_eq!(entries["desktop.computerName.example:7777"], "Work");
        let saved: Vec<super::super::Computer> =
            serde_json::from_str(&entries["desktop.computers"]).unwrap();
        assert_eq!(
            (&*saved[0].host, saved[0].port, &*saved[0].name),
            ("example", 7777, "Work")
        );
        assert_eq!(
            fs::read_to_string(src.join("viewer-store.json")).unwrap(),
            fixture
        );
        fs::remove_file(&dest).unwrap();
        prepare(&profile, Some(data)).unwrap();
        assert!(!dest.exists());
    }
    #[test]
    fn import_never_replaces_current_credentials_or_follows_a_link() {
        let root = tempfile::tempdir().unwrap();
        let data = root.path();
        let src = data.join("dev.leftcar.host");
        let dir = data.join("leftcar-host/viewer");
        fs::create_dir(&src).unwrap();
        fs::create_dir_all(&dir).unwrap();
        let origin = src.join("viewer-store.json");
        fs::write(&origin, r#"{"kv":{"legacy":"old"}}"#).unwrap();
        let dest = dir.join("credentials.json");
        fs::write(&dest, r#"{"current":"new"}"#).unwrap();
        import_store(&dir, data).unwrap();
        assert_eq!(fs::read_to_string(&dest).unwrap(), r#"{"current":"new"}"#);
        #[cfg(unix)]
        {
            fs::remove_file(dir.join(".viewer-store-checked")).unwrap();
            fs::remove_file(&dest).unwrap();
            fs::rename(&origin, src.join("private")).unwrap();
            std::os::unix::fs::symlink("private", origin).unwrap();
            import_store(&dir, data).unwrap();
            assert!(!dest.exists());
        }
    }
    #[test]
    fn legacy_store_moves_once_without_overwriting_windows() {
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let legacy = root.join("leftcar-viewer");
        let normal = root.join("leftcar-host/viewer");
        fs::create_dir_all(&legacy).unwrap();
        fs::create_dir_all(&normal).unwrap();
        fs::write(
            legacy.join("credentials.json"),
            r#"{"desktop.computerName.fixture:1234":"Fixture"}"#,
        )
        .unwrap();
        fs::write(normal.join("windows.json"), "new").unwrap();
        fs::write(legacy.join("windows.json"), "old").unwrap();
        let profile = StateProfile::resolve(None, None, Some(&root)).unwrap();
        assert_eq!(prepare(&profile, Some(&root)).unwrap(), normal);
        assert!(!legacy.join("credentials.json").exists());
        assert!(normal.join("credentials.json").exists());
        assert_eq!(fs::read(normal.join("windows.json")).unwrap(), b"new");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&normal).unwrap().permissions().mode() & 0o777,
                0o700
            );
            assert_eq!(
                fs::metadata(normal.join("credentials.json"))
                    .unwrap()
                    .permissions()
                    .mode()
                    & 0o777,
                0o600
            );
        }
        fs::remove_file(normal.join("credentials.json")).unwrap();
        fs::write(legacy.join("credentials.json"), "{}").unwrap();
        prepare(&profile, Some(&root)).unwrap();
        assert!(!normal.join("credentials.json").exists());
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn benchmark_viewer_never_imports_normal_credentials_and_corrupt_legacy_is_skipped() {
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let legacy = root.join("leftcar-viewer");
        fs::create_dir_all(&legacy).unwrap();
        fs::write(legacy.join("credentials.json"), b"invalid").unwrap();
        fs::write(
            legacy.join("windows.json"),
            br#"{"monitor":{"size":[800,600],"dock":"top","collapsed":true}}"#,
        )
        .unwrap();
        let benchmark = StateProfile::resolve(Some("lab"), Some(&root), Some(&root)).unwrap();
        // macOS resolves /var to /private/var; compare the canonical root.
        let canonical_root = fs::canonicalize(&root).unwrap();
        assert_eq!(
            prepare(&benchmark, Some(&root)).unwrap(),
            canonical_root.join("host-lab/viewer")
        );
        assert!(legacy.join("windows.json").exists());
        let normal = prepare(
            &StateProfile::resolve(None, None, Some(&root)).unwrap(),
            Some(&root),
        )
        .unwrap();
        assert!(!normal.join("credentials.json").exists());
        assert!(!legacy.join("windows.json").exists());
        let layout = super::super::layout::load(
            &normal,
            "monitor",
            Layout::new(60, super::super::ViewScale::Fit, false),
        )
        .unwrap();
        assert!(layout.collapsed);
        assert_eq!(layout.size, Some([800., 600.]));
        fs::remove_dir_all(root).unwrap();
    }
}
