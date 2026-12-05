use std::{path::PathBuf, process::Stdio};

#[derive(Default)]
pub(crate) struct LaunchGate(tokio::sync::Mutex<()>);

fn packaged_viewer() -> Option<PathBuf> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let path = std::env::current_exe()
        .ok()?
        .with_file_name("leftcar-viewer");
    path.is_file().then_some(path)
}

#[cfg(target_os = "linux")]
pub(crate) fn capture_backend() -> Result<crate::backend::SharedBackend, String> {
    crate::bootstrap::platform_backend().map_err(|capture_error| {
        let Some(viewer) = packaged_viewer() else {
            return capture_error;
        };
        eprintln!("Screen sharing unavailable: {capture_error}. Opening Leftcar in viewing mode.");
        let result = (|| {
            let mut child = std::process::Command::new(viewer)
                .arg("--attached")
                .stdin(Stdio::piped())
                .spawn()?;
            let _owner = child.stdin.take();
            child.wait()
        })();
        match result {
            Ok(status) if status.success() => std::process::exit(0),
            Ok(status) => format!("{capture_error}; viewing mode exited: {status}"),
            Err(error) => format!("{capture_error}; could not open viewing mode: {error}"),
        }
    })
}

#[tauri::command]
pub(crate) fn desktop_viewer_available() -> bool {
    packaged_viewer().is_some()
}

#[tauri::command]
pub(crate) async fn open_desktop_viewer(
    window: tauri::WebviewWindow,
    gate: tauri::State<'_, LaunchGate>,
    language: String,
) -> Result<(), String> {
    if window.label() != "main" || !matches!(language.as_str(), "ko" | "en") {
        return Err("Invalid desktop viewer request".into());
    }
    let _launch = gate
        .0
        .try_lock()
        .map_err(|_| "Viewing mode is already open")?;
    let viewer = packaged_viewer().ok_or("Viewing mode is not installed")?;
    let mut child = tokio::process::Command::new(viewer)
        .args(["--attached", "--lang", &language])
        .stdin(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|error| error.to_string())?;
    let _owner = child.stdin.take();
    let status = child.wait().await.map_err(|error| error.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("Viewing mode exited: {status}"))
    }
}
