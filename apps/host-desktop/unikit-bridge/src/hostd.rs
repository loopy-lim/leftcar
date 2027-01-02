use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, Once};
use std::time::{Duration, Instant};

struct ManagedHostd {
    child: Child,
}

enum DaemonState {
    Idle,
    Running(ManagedHostd),
    Failed { detail: String, failed_at: Instant },
}

const FAILURE_COOLDOWN: Duration = Duration::from_secs(15);

static HOST_DAEMON: Mutex<DaemonState> = Mutex::new(DaemonState::Idle);
static REGISTER_ATEXIT: Once = Once::new();

extern "C" fn cleanup_on_exit() {
    shutdown_managed_hostd();
}

pub fn shutdown_managed_hostd() {
    let mut guard = match HOST_DAEMON.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    if let DaemonState::Running(mut managed) = std::mem::replace(&mut *guard, DaemonState::Idle) {
        #[cfg(unix)]
        unsafe {
            libc::kill(managed.child.id() as libc::pid_t, libc::SIGTERM);
        }
        let deadline = Instant::now() + Duration::from_millis(800);
        loop {
            match managed.child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(25));
                }
                _ => {
                    let _ = managed.child.kill();
                    let _ = managed.child.wait();
                    break;
                }
            }
        }
    }
}

pub fn is_managed_running() -> bool {
    let mut guard = match HOST_DAEMON.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    if let DaemonState::Running(managed) = &mut *guard {
        match managed.child.try_wait() {
            Ok(None) => return true,
            _ => {
                *guard = DaemonState::Idle;
            }
        }
    }
    false
}

pub fn check_managed_exited() -> Option<String> {
    let mut guard = match HOST_DAEMON.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    let exited_status = match &mut *guard {
        DaemonState::Running(managed) => match managed.child.try_wait() {
            Ok(Some(status)) => Some(status),
            _ => None,
        },
        DaemonState::Failed { detail, .. } => return Some(detail.clone()),
        DaemonState::Idle => None,
    };
    let status = exited_status?;
    let mut detail = format!("leftcar-hostd exited ({status})");
    if let DaemonState::Running(mut managed) = std::mem::replace(&mut *guard, DaemonState::Idle)
        && let Some(stderr) = managed.child.stderr.take()
    {
        let mut buf = String::new();
        let _ = stderr.take(512).read_to_string(&mut buf);
        let trimmed = buf.trim();
        if !trimmed.is_empty() {
            detail = trimmed.to_string();
        }
    }
    *guard = DaemonState::Failed {
        detail: detail.clone(),
        failed_at: Instant::now(),
    };
    Some(detail)
}

pub fn resolve_hostd_binary() -> Option<PathBuf> {
    if let Some(explicit) = std::env::var_os("LEFTCAR_HOSTD_BIN").map(PathBuf::from)
        && explicit.is_file()
    {
        return Some(explicit);
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let sibling = dir.join("leftcar-hostd");
        if sibling.is_file() {
            return Some(sibling);
        }
    }
    if let Some(repo_root) = std::env::var_os("LEFTCAR_REPO_ROOT").map(PathBuf::from) {
        for profile in ["release", "debug"] {
            let candidate = repo_root
                .join("apps/host-desktop/src-tauri/target")
                .join(profile)
                .join("leftcar-hostd");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

pub fn auto_start_enabled() -> bool {
    !matches!(
        std::env::var("LEFTCAR_AUTO_START_HOSTD").as_deref(),
        Ok("0") | Ok("false") | Ok("off")
    )
}

pub fn ensure_hostd_spawned(token_path: &Path, port_path: &Path) -> Result<bool, String> {
    if !auto_start_enabled() {
        return Ok(false);
    }
    let mut guard = HOST_DAEMON
        .lock()
        .map_err(|_| "Host daemon lock poisoned".to_string())?;
    match &mut *guard {
        DaemonState::Running(managed) => match managed.child.try_wait() {
            Ok(None) => return Ok(true),
            _ => {
                *guard = DaemonState::Idle;
            }
        },
        DaemonState::Failed { detail, failed_at } => {
            if failed_at.elapsed() < FAILURE_COOLDOWN {
                return Err(detail.clone());
            }
            *guard = DaemonState::Idle;
        }
        DaemonState::Idle => {}
    }
    let Some(binary) = resolve_hostd_binary() else {
        return Ok(false);
    };
    let mut command = Command::new(&binary);
    command
        .arg("--panel-token-file")
        .arg(token_path)
        .arg("--panel-port-file")
        .arg(port_path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let child = command
        .spawn()
        .map_err(|error| format!("Failed to spawn {}: {error}", binary.display()))?;
    REGISTER_ATEXIT.call_once(|| unsafe {
        libc::atexit(cleanup_on_exit);
    });
    *guard = DaemonState::Running(ManagedHostd { child });
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_hostd_honors_explicit_binary_path() {
        let dir = tempfile::tempdir().unwrap();
        let fake_bin = dir.path().join("leftcar-hostd");
        std::fs::write(&fake_bin, b"#!/bin/sh\n").unwrap();
        unsafe {
            std::env::set_var("LEFTCAR_HOSTD_BIN", &fake_bin);
        }
        let resolved = resolve_hostd_binary();
        unsafe {
            std::env::remove_var("LEFTCAR_HOSTD_BIN");
        }
        assert_eq!(resolved.as_deref(), Some(fake_bin.as_path()));
    }
}
