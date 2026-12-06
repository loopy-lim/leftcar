use crate::settings::{HostSettings, SharedSettings, ViewScale, ViewSettings};
use std::{path::PathBuf, process::Stdio, sync::Arc};
use tokio::{io::AsyncWriteExt, process::ChildStdin, sync::Mutex};

#[derive(Default)]
pub(crate) struct LaunchGate(Mutex<Option<ChildStdin>>);

fn attach_line(lang: &str, settings: &HostSettings) -> String {
    format!(
        "{{\"v\":1,\"lang\":{},\"view\":{{\"diagnostics\":{},\"scale\":{}}}}}\n",
        serde_json::json!(lang),
        settings.view_diagnostics,
        serde_json::json!(settings.view_scale)
    )
}

async fn write_snapshot(writer: &mut ChildStdin, settings: &HostSettings) -> Result<(), String> {
    writer
        .write_all(attach_line(settings.language.as_str(), settings).as_bytes())
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub(crate) fn get_view_settings(settings: tauri::State<'_, Arc<SharedSettings>>) -> ViewSettings {
    settings.get().view_settings()
}

#[tauri::command]
pub(crate) fn set_view_settings(
    settings: tauri::State<'_, Arc<SharedSettings>>,
    diagnostics_default: Option<bool>,
    scale: Option<ViewScale>,
) -> Result<ViewSettings, String> {
    settings.set_view_settings(diagnostics_default, scale)
}

#[tauri::command]
pub(crate) async fn viewer_settings_changed(
    gate: tauri::State<'_, LaunchGate>,
    settings: tauri::State<'_, Arc<SharedSettings>>,
) -> Result<(), String> {
    if let Some(writer) = gate.0.lock().await.as_mut() {
        write_snapshot(writer, &settings.get()).await?;
    }
    Ok(())
}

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
        let profile =
            match crate::state_profile::StateProfile::from_environment(dirs::data_dir().as_deref())
            {
                Ok(profile) => profile,
                Err(error) => return error,
            };
        let settings = crate::settings::load_or_default(profile.file("settings.json").as_deref());
        let lang = settings.language.as_str();
        let result = (|| {
            use std::io::Write;
            let mut child = std::process::Command::new(viewer)
                .args(["--attached", "--lang", lang])
                .stdin(Stdio::piped())
                .spawn()?;
            let mut owner = child
                .stdin
                .take()
                .ok_or_else(|| std::io::Error::other("Missing viewer stdin"))?;
            owner.write_all(attach_line(lang, &settings).as_bytes())?;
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
    settings: tauri::State<'_, Arc<SharedSettings>>,
    language: String,
) -> Result<(), String> {
    if window.label() != "main" || !matches!(language.as_str(), "ko" | "en") {
        return Err("Invalid desktop viewer request".into());
    }
    let mut launch = gate.0.lock().await;
    if launch.is_some() {
        return Err("Viewing mode is already open".into());
    }
    let viewer = packaged_viewer().ok_or("Viewing mode is not installed")?;
    let mut child = tokio::process::Command::new(viewer)
        .args(["--attached", "--lang", &language])
        .stdin(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|error| error.to_string())?;
    let mut writer = child.stdin.take().ok_or("Missing viewer stdin")?;
    write_snapshot(&mut writer, &settings.get()).await?;
    *launch = Some(writer);
    drop(launch);
    let status = child.wait().await;
    *gate.0.lock().await = None;
    let status = status.map_err(|error| error.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("Viewing mode exited: {status}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attach_line_is_one_ordered_json_snapshot() {
        let settings = HostSettings::default();
        assert_eq!(
            attach_line("ko", &settings),
            "{\"v\":1,\"lang\":\"ko\",\"view\":{\"diagnostics\":false,\"scale\":\"fit\"}}\n"
        );
        let settings = HostSettings {
            view_diagnostics: true,
            view_scale: ViewScale::Native,
            ..settings
        };
        assert_eq!(
            attach_line("en", &settings),
            "{\"v\":1,\"lang\":\"en\",\"view\":{\"diagnostics\":true,\"scale\":\"native\"}}\n"
        );
    }
}
