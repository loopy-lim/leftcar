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
        use viewer_app_core::pairing::{parse_recent_hosts_strict, RECENT_HOSTS_KEY};
        parse_recent_hosts_strict(entries.get(RECENT_HOSTS_KEY).map(String::as_str)).is_ok()
            && entries
                .get("desktop.lastTarget")
                .is_none_or(|v| serde_json::from_str::<super::HostTarget>(v).is_ok())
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
        migrate(&dir, data.ok_or("no data directory")?).map_err(msg)?;
    }
    Ok(dir)
}

#[cfg(test)]
mod tests {
    use super::super::Layout;
    use super::*;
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
