mod hostd;
mod qr;
mod tray;
mod viewer;

#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(default, rename_all = "camelCase")]
pub struct TraySnapshotInput {
    pub title: String,
    pub detail: String,
    pub sharing: bool,
    pub show_label: String,
    pub pairing_label: String,
    pub stop_label: String,
    pub quit_label: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TrayAction {
    Activate,
    Show,
    Pairing,
    StopSharing,
    Quit,
}

#[derive(Serialize, Deserialize, JsonSchema)]
pub struct TrayUpdateOutput {
    pub ok: bool,
    pub detail: String,
}

#[derive(Serialize, Deserialize, JsonSchema, Default)]
pub struct TrayActionsOutput {
    pub actions: Vec<TrayAction>,
}

use rustix::fs::OFlags;
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use unikit_bridge::prelude::*;
use viewer_desktop::InputEvent;

const MAX_RESPONSE_BYTES: usize = 8 * 1024 * 1024;
const MAX_STORE_BYTES: usize = 512 * 1024;
const PANEL_CONNECT_TIMEOUT: Duration = Duration::from_millis(800);
const PANEL_IO_TIMEOUT: Duration = Duration::from_millis(1_500);
const PANEL_DIALOG_TIMEOUT: Duration = Duration::from_secs(300);
const SNAPSHOT_TOTAL_DEADLINE: Duration = Duration::from_millis(1_500);
const PROBE_TOTAL_DEADLINE: Duration = Duration::from_millis(1_200);
const MAX_PROBE_ADDRS: usize = 2;

#[derive(Serialize, Deserialize, JsonSchema)]
pub struct EmptyInput {}

#[derive(Serialize, Deserialize, JsonSchema)]
pub struct PanelRequestInput {
    pub command: String,
    pub payload: String,
}

#[derive(Serialize, Deserialize, JsonSchema)]
pub struct PanelRequestOutput {
    pub result: String,
}

#[derive(Serialize, Deserialize, JsonSchema)]
pub struct HostSnapshotOutput {
    pub payload: String,
}

#[derive(Serialize, Deserialize, JsonSchema)]
pub struct QrMatrixInput {
    pub payload: String,
}

#[derive(Serialize, Deserialize, JsonSchema)]
pub struct QrMatrixOutput {
    pub size: u32,
    pub modules: String,
}

#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, PartialEq, Eq)]
pub struct SavedComputer {
    pub name: String,
    pub host: String,
    pub port: u16,
}

#[derive(Serialize, Deserialize, JsonSchema)]
pub struct SaveComputerInput {
    pub name: String,
    pub host: String,
    pub port: u32,
}

#[derive(Serialize, Deserialize, JsonSchema)]
pub struct ForgetComputerInput {
    pub host: String,
    pub port: u32,
}

#[derive(Serialize, Deserialize, JsonSchema)]
pub struct ViewerComputersOutput {
    pub computers: String,
}

#[derive(Serialize, Deserialize, JsonSchema)]
pub struct ProbeComputerInput {
    pub host: String,
    pub port: u32,
}

#[derive(Serialize, Deserialize, JsonSchema)]
pub struct ProbeComputerOutput {
    pub reachable: bool,
    pub latency: u32,
    pub error: String,
}

#[derive(Serialize, Deserialize, JsonSchema)]
pub struct ViewerPairInput {
    pub host: String,
    pub port: u32,
    pub code: String,
    pub device_name: String,
}

#[derive(Serialize, Deserialize, JsonSchema)]
pub struct ViewerCatalogInput {
    pub host: String,
    pub port: u32,
}

#[derive(Serialize, Deserialize, JsonSchema)]
pub struct ViewerOpenStreamInput {
    pub host: String,
    pub port: u32,
    pub source_id: String,
    pub source_index: u32,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub surface_name: String,
}

#[derive(Serialize, Deserialize, JsonSchema)]
pub struct ViewerControlInput {
    pub enabled: bool,
}

#[derive(Serialize, Deserialize, JsonSchema)]
pub struct ViewerSendInput {
    pub kind: String,
    pub x: u32,
    pub y: u32,
    pub button: u32,
    pub down: bool,
    pub scroll_h: i32,
    pub scroll_v: i32,
    pub key_code: u32,
    pub meta_state: u32,
    pub text: String,
}

#[derive(Serialize, Deserialize, JsonSchema)]
pub struct JsonPayloadOutput {
    pub payload: String,
}

#[derive(Serialize, Deserialize, JsonSchema)]
pub struct OkOutput {
    pub ok: bool,
}

#[derive(Deserialize)]
struct PanelResponseEnvelope {
    ok: bool,
    #[serde(default)]
    result: serde_json::Value,
    #[serde(default)]
    error: String,
}

struct PanelSession {
    writer: TcpStream,
    reader: BufReader<TcpStream>,
    next_id: u64,
}

impl PanelSession {
    fn connect(port: u16, token: &str, timeout: Duration) -> Result<Self> {
        let addr: SocketAddr = ([127, 0, 0, 1], port).into();
        let stream = TcpStream::connect_timeout(&addr, timeout.min(PANEL_CONNECT_TIMEOUT))
            .map_err(|error| {
                UnikitError::internal(format!(
                    "Failed to connect to leftcar-hostd panel on 127.0.0.1:{port}: {error}"
                ))
            })?;
        let _ = stream.set_nodelay(true);
        let _ = stream.set_read_timeout(Some(timeout));
        let _ = stream.set_write_timeout(Some(timeout));

        let mut writer = stream.try_clone().map_err(|error| {
            UnikitError::internal(format!("Panel stream clone failed: {error}"))
        })?;
        writer
            .write_all(token.as_bytes())
            .and_then(|_| writer.write_all(b"\n"))
            .and_then(|_| writer.flush())
            .map_err(|error| UnikitError::internal(format!("Panel auth write failed: {error}")))?;

        Ok(Self {
            writer,
            reader: BufReader::new(stream),
            next_id: 1,
        })
    }

    fn set_remaining_timeout(&mut self, deadline: Instant) -> Result<()> {
        let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
            return Err(UnikitError::internal("Panel request deadline exceeded"));
        };
        if remaining.is_zero() {
            return Err(UnikitError::internal("Panel request deadline exceeded"));
        }
        let socket = self.reader.get_ref();
        let _ = socket.set_read_timeout(Some(remaining));
        let _ = socket.set_write_timeout(Some(remaining));
        Ok(())
    }

    fn call(
        &mut self,
        command: &str,
        args: serde_json::Value,
        deadline: Instant,
    ) -> Result<serde_json::Value> {
        validate_panel_command(command)?;
        self.set_remaining_timeout(deadline)?;
        let id = self.next_id;
        self.next_id += 1;
        let request = serde_json::json!({
            "id": id,
            "command": command,
            "args": args,
        });
        let frame = format!("{request}\n");
        self.writer
            .write_all(frame.as_bytes())
            .and_then(|_| self.writer.flush())
            .map_err(|error| UnikitError::internal(format!("Panel write failed: {error}")))?;

        let line = read_capped_line(&mut self.reader, MAX_RESPONSE_BYTES)?;
        if line.is_empty() {
            return Err(UnikitError::internal(
                "leftcar-hostd closed the panel connection (token mismatch or host restarted)",
            ));
        }
        let response: PanelResponseEnvelope = serde_json::from_slice(&line).map_err(|error| {
            UnikitError::internal(format!("Invalid panel JSON response: {error}"))
        })?;
        if response.ok {
            Ok(response.result)
        } else if response.error.is_empty() {
            Err(UnikitError::internal("Panel command failed without detail"))
        } else {
            Err(UnikitError::internal(response.error))
        }
    }
}

fn env_absolute_path(key: &str) -> Option<PathBuf> {
    std::env::var_os(key)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
}

fn panel_paths() -> Result<(PathBuf, PathBuf)> {
    let runtime_dir = env_absolute_path("XDG_RUNTIME_DIR");
    let token_path = env_absolute_path("LEFTCAR_PANEL_TOKEN_FILE")
        .or_else(|| {
            runtime_dir
                .as_ref()
                .map(|dir| dir.join("leftcar/panel-token"))
        })
        .ok_or_else(|| {
            UnikitError::internal(
                "LEFTCAR_PANEL_TOKEN_FILE or XDG_RUNTIME_DIR is required to locate leftcar-hostd",
            )
        })?;
    let port_path = env_absolute_path("LEFTCAR_PANEL_PORT_FILE")
        .or_else(|| {
            runtime_dir
                .as_ref()
                .map(|dir| dir.join("leftcar/panel-port"))
        })
        .ok_or_else(|| {
            UnikitError::internal(
                "LEFTCAR_PANEL_PORT_FILE or XDG_RUNTIME_DIR is required to locate leftcar-hostd",
            )
        })?;
    Ok((token_path, port_path))
}

fn viewer_store_path() -> Result<PathBuf> {
    if let Some(explicit) = env_absolute_path("LEFTCAR_VIEWER_STORE_FILE") {
        return Ok(explicit);
    }
    let app_data = env_absolute_path("UNIKIT_ENGINE_APP_DATA")
        .or_else(|| env_absolute_path("XDG_DATA_HOME").map(|dir| dir.join("leftcar-host")))
        .ok_or_else(|| {
            UnikitError::internal("Missing UNIKIT_ENGINE_APP_DATA for desktop viewer storage")
        })?;
    Ok(app_data.join("viewer-computers.json"))
}

fn read_panel_credentials(token_path: &Path, port_path: &Path) -> Result<(u16, String)> {
    let token = fs::read_to_string(token_path)
        .map_err(|error| {
            UnikitError::internal(format!(
                "Cannot read leftcar-hostd token at {}: {error}",
                token_path.display()
            ))
        })?
        .trim()
        .to_string();
    if token.is_empty()
        || token
            .bytes()
            .any(|byte| byte == b'\n' || byte == b'\r' || byte == 0)
    {
        return Err(UnikitError::internal("Invalid leftcar-hostd panel token"));
    }
    let raw_port = fs::read_to_string(port_path)
        .map_err(|error| {
            UnikitError::internal(format!(
                "Cannot read leftcar-hostd port at {}: {error}",
                port_path.display()
            ))
        })?
        .trim()
        .to_string();
    let port: u16 = raw_port
        .parse()
        .map_err(|_| UnikitError::internal(format!("Invalid leftcar-hostd port: {raw_port}")))?;
    if port == 0 {
        return Err(UnikitError::internal("Invalid leftcar-hostd port: 0"));
    }
    Ok((port, token))
}

fn read_capped_line(reader: &mut impl BufRead, max_bytes: usize) -> Result<Vec<u8>> {
    let mut output = Vec::new();
    loop {
        let chunk = reader
            .fill_buf()
            .map_err(|error| UnikitError::internal(format!("Panel read failed: {error}")))?;
        if chunk.is_empty() {
            return Ok(output);
        }
        if let Some(newline) = chunk.iter().position(|&byte| byte == b'\n') {
            if output.len() + newline > max_bytes {
                return Err(UnikitError::internal("Panel response exceeded byte limit"));
            }
            output.extend_from_slice(&chunk[..newline]);
            reader.consume(newline + 1);
            if output.last() == Some(&b'\r') {
                output.pop();
            }
            return Ok(output);
        }
        if output.len() + chunk.len() > max_bytes {
            return Err(UnikitError::internal("Panel response exceeded byte limit"));
        }
        output.extend_from_slice(chunk);
        let consumed = chunk.len();
        reader.consume(consumed);
    }
}

fn validate_panel_command(command: &str) -> Result<()> {
    if command.is_empty()
        || command
            .bytes()
            .any(|byte| byte.is_ascii_control() || byte.is_ascii_whitespace())
    {
        return Err(UnikitError::invalid_args("Invalid panel command name"));
    }
    Ok(())
}

fn command_io_timeout(command: &str) -> Duration {
    if command == "add_share_files" {
        PANEL_DIALOG_TIMEOUT
    } else {
        PANEL_IO_TIMEOUT
    }
}

fn send_panel_command(
    port: u16,
    token: &str,
    command: &str,
    args: serde_json::Value,
) -> Result<serde_json::Value> {
    validate_panel_command(command)?;
    let timeout = command_io_timeout(command);
    let deadline = Instant::now() + timeout;
    let mut session = PanelSession::connect(port, token, timeout)?;
    session.call(command, args, deadline)
}

fn fetch_batched_snapshot(port: u16, token: &str) -> Result<serde_json::Value> {
    let deadline = Instant::now() + SNAPSHOT_TOTAL_DEADLINE;
    let mut session = PanelSession::connect(port, token, SNAPSHOT_TOTAL_DEADLINE)?;

    let status = session.call("get_status", serde_json::Value::Null, deadline)?;
    let pending_pairings =
        session.call("list_pending_pairings", serde_json::Value::Null, deadline)?;
    let paired_state = session.call(
        "list_paired_device_state",
        serde_json::Value::Null,
        deadline,
    )?;

    let mut partial_errors = Vec::new();
    let mut optional_call = |session: &mut PanelSession, cmd: &str| -> Option<serde_json::Value> {
        match session.call(cmd, serde_json::Value::Null, deadline) {
            Ok(value) => Some(value),
            Err(error) => {
                partial_errors.push(format!("{cmd}: {error}"));
                None
            }
        }
    };

    let sources =
        optional_call(&mut session, "list_host_sources").unwrap_or_else(|| serde_json::json!([]));
    let control_port = optional_call(&mut session, "get_control_port").and_then(|v| v.as_u64());
    let lan_ip = match session.call("get_lan_ip", serde_json::Value::Null, deadline) {
        Ok(value) => value.as_str().map(ToString::to_string),
        Err(_) => None,
    };
    let screen_permission =
        optional_call(&mut session, "get_screen_permission").and_then(|v| v.as_bool());
    let input_permission =
        optional_call(&mut session, "get_input_permission").and_then(|v| v.as_bool());
    let file_share_enabled =
        optional_call(&mut session, "get_file_share").and_then(|v| v.as_bool());
    let share_queue =
        optional_call(&mut session, "list_share_queue").unwrap_or_else(|| serde_json::json!([]));
    let input_requests =
        match session.call("list_input_requests", serde_json::Value::Null, deadline) {
            Ok(value) => value,
            Err(_) => serde_json::json!([]),
        };

    Ok(serde_json::json!({
        "runtime": {
            "connected": true,
            "port": port,
            "detail": "",
            "managed": hostd::is_managed_running(),
        },
        "sessions": status.get("sessions").cloned().unwrap_or_else(|| serde_json::json!([])),
        "inputRequests": input_requests,
        "pendingPairings": pending_pairings,
        "pairedState": paired_state,
        "sources": sources,
        "controlPort": control_port,
        "lanIp": lan_ip,
        "screenPermission": screen_permission,
        "inputPermission": input_permission,
        "fileShareEnabled": file_share_enabled,
        "shareQueue": share_queue,
        "partialErrors": partial_errors,
    }))
}

fn validate_port(port: u32) -> Result<u16> {
    if port == 0 || port > u16::MAX as u32 {
        return Err(UnikitError::invalid_args(
            "Port must be between 1 and 65535",
        ));
    }
    Ok(port as u16)
}

fn validate_host(raw: &str) -> Result<String> {
    let host = raw.trim();
    if host.is_empty()
        || host.len() > 253
        || host
            .bytes()
            .any(|byte| byte.is_ascii_whitespace() || byte.is_ascii_control())
    {
        return Err(UnikitError::invalid_args("Invalid computer address"));
    }
    Ok(host.to_string())
}

fn read_computers(path: &Path) -> Result<Vec<SavedComputer>> {
    let file = match OpenOptions::new()
        .read(true)
        .custom_flags((OFlags::NOFOLLOW | OFlags::NONBLOCK).bits() as i32)
        .open(path)
    {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => {
            return Err(UnikitError::internal(format!(
                "Cannot open viewer storage: {error}"
            )));
        }
    };
    let meta = file.metadata().map_err(|error| {
        UnikitError::internal(format!("Cannot inspect viewer storage: {error}"))
    })?;
    if !meta.is_file() || meta.nlink() != 1 || meta.len() > MAX_STORE_BYTES as u64 {
        return Err(UnikitError::internal("Invalid desktop viewer storage file"));
    }
    let mut raw = String::new();
    file.take(MAX_STORE_BYTES as u64 + 1)
        .read_to_string(&mut raw)
        .map_err(|error| UnikitError::internal(format!("Cannot read viewer storage: {error}")))?;
    if raw.len() > MAX_STORE_BYTES {
        return Err(UnikitError::internal(
            "Viewer storage file exceeded size limit",
        ));
    }
    serde_json::from_str::<Vec<SavedComputer>>(&raw)
        .map_err(|error| UnikitError::internal(format!("Corrupt viewer storage JSON: {error}")))
}

fn write_computers(path: &Path, computers: &[SavedComputer]) -> Result<()> {
    let serialized = serde_json::to_string_pretty(computers)
        .map_err(|error| UnikitError::internal(format!("Cannot serialize computers: {error}")))?;
    if serialized.len() > MAX_STORE_BYTES {
        return Err(UnikitError::invalid_args("Too many saved computers"));
    }
    let parent = path
        .parent()
        .ok_or_else(|| UnikitError::internal("Viewer storage path has no parent directory"))?;
    fs::create_dir_all(parent).map_err(|error| {
        UnikitError::internal(format!("Cannot create storage directory: {error}"))
    })?;
    let mut temp = tempfile::NamedTempFile::new_in(parent).map_err(|error| {
        UnikitError::internal(format!("Cannot create temp storage file: {error}"))
    })?;
    temp.write_all(serialized.as_bytes())
        .and_then(|_| temp.as_file().sync_all())
        .map_err(|error| UnikitError::internal(format!("Cannot write viewer storage: {error}")))?;
    temp.persist(path).map_err(|error| {
        UnikitError::internal(format!("Cannot persist viewer storage: {error}"))
    })?;
    File::open(parent)
        .and_then(|dir| dir.sync_all())
        .map_err(|error| {
            UnikitError::internal(format!("Cannot sync viewer storage directory: {error}"))
        })?;
    Ok(())
}

fn wait_for_hostd_snapshot(
    token_path: &Path,
    port_path: &Path,
) -> std::result::Result<Option<serde_json::Value>, String> {
    let deadline = Instant::now() + Duration::from_millis(1_500);
    while Instant::now() < deadline {
        if let Some(failure) = hostd::check_managed_exited() {
            return Err(failure);
        }
        if let Ok((port, token)) = read_panel_credentials(token_path, port_path)
            && let Ok(snapshot) = fetch_batched_snapshot(port, &token)
        {
            return Ok(Some(snapshot));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Ok(None)
}

#[command]
pub fn leftcar_panel_request(input: PanelRequestInput) -> Result<PanelRequestOutput> {
    let args = if input.payload.trim().is_empty() {
        serde_json::Value::Null
    } else {
        serde_json::from_str(&input.payload)
            .map_err(|error| UnikitError::invalid_args(format!("Invalid JSON payload: {error}")))?
    };
    let (token_path, port_path) = panel_paths()?;
    let (port, token) = read_panel_credentials(&token_path, &port_path)?;
    let result = send_panel_command(port, &token, &input.command, args)?;
    let serialized = serde_json::to_string(&result).map_err(|error| {
        UnikitError::internal(format!("Failed to encode panel result: {error}"))
    })?;
    Ok(PanelRequestOutput { result: serialized })
}

#[command]
pub fn leftcar_host_snapshot(_: EmptyInput) -> Result<HostSnapshotOutput> {
    let offline = |port: u16, detail: String| -> Result<HostSnapshotOutput> {
        let payload = serde_json::json!({
            "runtime": {
                "connected": false,
                "port": port,
                "detail": detail,
                "managed": hostd::is_managed_running(),
            },
            "sessions": [],
            "inputRequests": [],
            "pendingPairings": [],
            "pairedState": { "revision": -1, "devices": [] },
            "sources": [],
            "controlPort": null,
            "lanIp": null,
            "screenPermission": null,
            "inputPermission": null,
            "fileShareEnabled": null,
            "shareQueue": [],
            "partialErrors": [],
        });
        Ok(HostSnapshotOutput {
            payload: payload.to_string(),
        })
    };

    let (token_path, port_path) = match panel_paths() {
        Ok(paths) => paths,
        Err(error) => return offline(0, error.to_string()),
    };
    let first_error = match read_panel_credentials(&token_path, &port_path) {
        Ok((port, token)) => match fetch_batched_snapshot(port, &token) {
            Ok(snapshot) => {
                return Ok(HostSnapshotOutput {
                    payload: snapshot.to_string(),
                });
            }
            Err(error) => (port, error.to_string()),
        },
        Err(error) => (0, error.to_string()),
    };

    match hostd::ensure_hostd_spawned(&token_path, &port_path) {
        Ok(true) => match wait_for_hostd_snapshot(&token_path, &port_path) {
            Ok(Some(snapshot)) => Ok(HostSnapshotOutput {
                payload: snapshot.to_string(),
            }),
            Ok(None) => offline(
                first_error.0,
                "Started leftcar-hostd; waiting for panel readiness".to_string(),
            ),
            Err(exit_detail) => offline(first_error.0, exit_detail),
        },
        Ok(false) => offline(first_error.0, first_error.1),
        Err(spawn_error) => offline(first_error.0, spawn_error),
    }
}

#[command]
pub fn leftcar_render_qr_matrix(input: QrMatrixInput) -> Result<QrMatrixOutput> {
    let (size, modules) = qr::encode_qr_matrix(&input.payload)?;
    Ok(QrMatrixOutput { size, modules })
}

#[command]
pub fn leftcar_viewer_list_computers(_: EmptyInput) -> Result<ViewerComputersOutput> {
    let path = viewer_store_path()?;
    let computers = read_computers(&path)?;
    let serialized = serde_json::to_string(&computers)
        .map_err(|error| UnikitError::internal(format!("Cannot serialize computers: {error}")))?;
    Ok(ViewerComputersOutput {
        computers: serialized,
    })
}

#[command]
pub fn leftcar_viewer_save_computer(input: SaveComputerInput) -> Result<ViewerComputersOutput> {
    let host = validate_host(&input.host)?;
    let port = validate_port(input.port)?;
    let trimmed_name = input.name.trim();
    let name = if trimmed_name.is_empty() {
        host.clone()
    } else if trimmed_name.chars().count() > 120 {
        return Err(UnikitError::invalid_args("Computer name is too long"));
    } else {
        trimmed_name.to_string()
    };

    let path = viewer_store_path()?;
    let mut computers = read_computers(&path)?;
    computers.retain(|entry| !(entry.host == host && entry.port == port));
    computers.insert(0, SavedComputer { name, host, port });
    write_computers(&path, &computers)?;
    let serialized = serde_json::to_string(&computers)
        .map_err(|error| UnikitError::internal(format!("Cannot serialize computers: {error}")))?;
    Ok(ViewerComputersOutput {
        computers: serialized,
    })
}

#[command]
pub fn leftcar_viewer_forget_computer(input: ForgetComputerInput) -> Result<ViewerComputersOutput> {
    let host = validate_host(&input.host)?;
    let port = validate_port(input.port)?;
    let path = viewer_store_path()?;
    let mut computers = read_computers(&path)?;
    computers.retain(|entry| !(entry.host == host && entry.port == port));
    write_computers(&path, &computers)?;
    let serialized = serde_json::to_string(&computers)
        .map_err(|error| UnikitError::internal(format!("Cannot serialize computers: {error}")))?;
    Ok(ViewerComputersOutput {
        computers: serialized,
    })
}

#[command]
pub fn leftcar_probe_computer(input: ProbeComputerInput) -> Result<ProbeComputerOutput> {
    let host = validate_host(&input.host)?;
    let port = validate_port(input.port)?;
    let started = Instant::now();
    let deadline = started + PROBE_TOTAL_DEADLINE;
    let addrs: Vec<SocketAddr> = match (host.as_str(), port).to_socket_addrs() {
        Ok(iter) => iter.take(MAX_PROBE_ADDRS).collect(),
        Err(error) => {
            return Ok(ProbeComputerOutput {
                reachable: false,
                latency: 0,
                error: error.to_string(),
            });
        }
    };
    if addrs.is_empty() {
        return Ok(ProbeComputerOutput {
            reachable: false,
            latency: 0,
            error: "Address resolved to no endpoints".to_string(),
        });
    }
    let mut last_error = String::new();
    for addr in addrs {
        let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
            last_error = "Connection probe timed out".to_string();
            break;
        };
        if remaining.is_zero() {
            last_error = "Connection probe timed out".to_string();
            break;
        }
        match TcpStream::connect_timeout(&addr, remaining) {
            Ok(_) => {
                let elapsed = started.elapsed().as_millis().min(u32::MAX as u128) as u32;
                return Ok(ProbeComputerOutput {
                    reachable: true,
                    latency: elapsed,
                    error: String::new(),
                });
            }
            Err(error) => last_error = error.to_string(),
        }
    }
    Ok(ProbeComputerOutput {
        reachable: false,
        latency: 0,
        error: last_error,
    })
}

#[command]
pub fn leftcar_viewer_discover(_: EmptyInput) -> Result<JsonPayloadOutput> {
    let found = viewer::discover_nearby()?;
    Ok(JsonPayloadOutput {
        payload: found.to_string(),
    })
}

#[command]
pub fn leftcar_viewer_pair(input: ViewerPairInput) -> Result<JsonPayloadOutput> {
    let host = validate_host(&input.host)?;
    let port = validate_port(input.port)?;
    let state = viewer::start_pair_with_code(&host, port, &input.code, &input.device_name)?;
    let payload = serde_json::to_string(&state)
        .map_err(|error| UnikitError::internal(format!("Cannot encode pair state: {error}")))?;
    Ok(JsonPayloadOutput { payload })
}

#[command]
pub fn leftcar_viewer_pair_state(_: EmptyInput) -> Result<JsonPayloadOutput> {
    let state = viewer::pair_state();
    let payload = serde_json::to_string(&state)
        .map_err(|error| UnikitError::internal(format!("Cannot encode pair state: {error}")))?;
    Ok(JsonPayloadOutput { payload })
}

#[command]
pub fn leftcar_viewer_cancel_pair(_: EmptyInput) -> Result<OkOutput> {
    Ok(OkOutput {
        ok: viewer::cancel_active_pair(),
    })
}

#[command]
pub fn leftcar_viewer_catalog(input: ViewerCatalogInput) -> Result<JsonPayloadOutput> {
    let host = validate_host(&input.host)?;
    let port = validate_port(input.port)?;
    let catalog = viewer::fetch_catalog(&host, port)?;
    Ok(JsonPayloadOutput {
        payload: catalog.to_string(),
    })
}

#[command]
pub fn leftcar_viewer_open_stream(input: ViewerOpenStreamInput) -> Result<JsonPayloadOutput> {
    let host = validate_host(&input.host)?;
    let port = validate_port(input.port)?;
    let source_id =
        (!input.source_id.trim().is_empty()).then(|| input.source_id.trim().to_string());
    let surface =
        (!input.surface_name.trim().is_empty()).then(|| input.surface_name.trim().to_string());
    let snapshot = viewer::open_stream(viewer::OpenStreamSpec {
        host,
        port,
        source_id,
        source_index: input.source_index,
        width: input.width,
        height: input.height,
        fps: input.fps,
        surface_name: surface,
    })?;
    let payload = serde_json::to_string(&snapshot)
        .map_err(|error| UnikitError::internal(format!("Cannot encode stream state: {error}")))?;
    Ok(JsonPayloadOutput { payload })
}

#[command]
pub fn leftcar_viewer_close_stream(_: EmptyInput) -> Result<OkOutput> {
    viewer::close_stream();
    Ok(OkOutput { ok: true })
}

#[command]
pub fn leftcar_viewer_stream_state(_: EmptyInput) -> Result<JsonPayloadOutput> {
    let snapshot = viewer::stream_state();
    let payload = serde_json::to_string(&snapshot)
        .map_err(|error| UnikitError::internal(format!("Cannot encode stream state: {error}")))?;
    Ok(JsonPayloadOutput { payload })
}

#[command]
pub fn leftcar_tray_update(input: TraySnapshotInput) -> Result<TrayUpdateOutput> {
    Ok(tray::update(input))
}

#[command]
pub fn leftcar_tray_take_actions(_: EmptyInput) -> Result<TrayActionsOutput> {
    Ok(TrayActionsOutput {
        actions: tray::take_actions(),
    })
}

#[command]
pub fn leftcar_quit(_: EmptyInput) -> Result<OkOutput> {
    tray::quit()
}

#[command]
pub fn leftcar_viewer_set_control(input: ViewerControlInput) -> Result<OkOutput> {
    viewer::set_stream_control(input.enabled)?;
    Ok(OkOutput { ok: true })
}

#[command]
pub fn leftcar_viewer_send_input(input: ViewerSendInput) -> Result<OkOutput> {
    let x = input.x.min(u16::MAX as u32) as u16;
    let y = input.y.min(u16::MAX as u32) as u16;
    let event = match input.kind.as_str() {
        "move" => InputEvent::PointerMove {
            x,
            y,
            buttons: input.button,
        },
        "button" => InputEvent::PointerButton {
            x,
            y,
            button: input.button.min(u8::MAX as u32) as u8,
            down: input.down,
        },
        "scroll" => InputEvent::Scroll {
            h: input.scroll_h,
            v: input.scroll_v,
        },
        "key" => InputEvent::Key {
            key_code: input.key_code.min(u16::MAX as u32) as u16,
            meta_state: input.meta_state,
            down: input.down,
            repeat: 0,
        },
        "text" => InputEvent::Text(input.text),
        "release_all" => InputEvent::ReleaseAll,
        _ => return Err(UnikitError::invalid_args("Unknown viewer input kind")),
    };
    viewer::send_stream_input(event)?;
    Ok(OkOutput { ok: true })
}

pub fn register_commands(builder: PackageBuilder) -> PackageBuilder {
    register!(
        builder,
        leftcar_panel_request,
        leftcar_host_snapshot,
        leftcar_render_qr_matrix,
        leftcar_viewer_list_computers,
        leftcar_viewer_save_computer,
        leftcar_viewer_forget_computer,
        leftcar_probe_computer,
        leftcar_viewer_discover,
        leftcar_viewer_pair,
        leftcar_viewer_pair_state,
        leftcar_viewer_cancel_pair,
        leftcar_viewer_catalog,
        leftcar_viewer_open_stream,
        leftcar_viewer_close_stream,
        leftcar_viewer_stream_state,
        leftcar_viewer_set_control,
        leftcar_viewer_send_input,
        leftcar_tray_update,
        leftcar_tray_take_actions,
        leftcar_quit
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::os::unix::fs::symlink;
    use std::thread;

    #[test]
    fn every_command_function_is_registered() {
        let schema = register_commands(Package::builder("dev.leftcar.test"))
            .build()
            .generate_typescript()
            .expect("package schema");
        let commands: serde_json::Value = serde_json::from_str(&schema.schema_json).unwrap();
        let registered: Vec<String> = commands["commands"]
            .as_array()
            .unwrap()
            .iter()
            .map(|command| command["name"].as_str().unwrap().to_string())
            .collect();
        for line in include_str!("lib.rs").lines() {
            let Some(signature) = line.trim().strip_prefix("pub fn leftcar_") else {
                continue;
            };
            let snake = format!("leftcar_{}", signature.split(['(', ' ']).next().unwrap());
            let camel: String = snake
                .split('_')
                .enumerate()
                .map(|(index, part)| match index {
                    0 => part.to_string(),
                    _ => format!("{}{}", part[..1].to_ascii_uppercase(), &part[1..]),
                })
                .collect();
            assert!(
                registered.contains(&camel),
                "{camel} is missing from register_commands"
            );
        }
    }

    fn spawn_mock_panel(expected_token: &'static str) -> u16 {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut writer = stream.try_clone().unwrap();
            let mut reader = BufReader::new(stream);
            let mut token_line = String::new();
            reader.read_line(&mut token_line).unwrap();
            if token_line.trim() != expected_token {
                return;
            }
            loop {
                let mut req_line = String::new();
                let bytes = reader.read_line(&mut req_line).unwrap_or(0);
                if bytes == 0 {
                    break;
                }
                let req: serde_json::Value = serde_json::from_str(&req_line).unwrap();
                let id = req["id"].as_u64().unwrap_or(1);
                let response = match req["command"].as_str().unwrap_or("") {
                    "get_control_port" => {
                        serde_json::json!({ "id": id, "ok": true, "result": 7777 })
                    }
                    "get_lan_ip" => {
                        serde_json::json!({ "id": id, "ok": true, "result": "192.168.1.24" })
                    }
                    "get_screen_permission" => {
                        serde_json::json!({ "id": id, "ok": false, "error": "portal unavailable" })
                    }
                    "get_input_permission" => {
                        serde_json::json!({ "id": id, "ok": true, "result": false })
                    }
                    "get_file_share" => {
                        serde_json::json!({ "id": id, "ok": true, "result": true })
                    }
                    "list_share_queue" => {
                        serde_json::json!({ "id": id, "ok": true, "result": [{ "queueId": "q1", "name": "notes.pdf", "size": 4096 }] })
                    }
                    "list_input_requests" => {
                        serde_json::json!({ "id": id, "ok": true, "result": [{ "session": 7, "device": "Galaxy Tab S9", "ageMs": 1200 }] })
                    }
                    "get_status" => {
                        serde_json::json!({ "id": id, "ok": true, "result": { "sessions": [] } })
                    }
                    "list_pending_pairings" => {
                        serde_json::json!({ "id": id, "ok": true, "result": [] })
                    }
                    "list_paired_device_state" => {
                        serde_json::json!({ "id": id, "ok": true, "result": { "revision": 2, "devices": [] } })
                    }
                    "list_host_sources" => {
                        serde_json::json!({ "id": id, "ok": true, "result": [{ "sourceId": "dp-1", "index": 0, "name": "DP-1", "width": 2560, "height": 1440 }] })
                    }
                    "echo" => serde_json::json!({ "id": id, "ok": true, "result": req["args"] }),
                    other => {
                        serde_json::json!({ "id": id, "ok": false, "error": format!("unknown: {other}") })
                    }
                };
                if writeln!(writer, "{response}").is_err() || writer.flush().is_err() {
                    break;
                }
            }
        });
        port
    }

    #[test]
    fn panel_request_authenticates_and_round_trips_json() {
        let port = spawn_mock_panel("secret-token");
        let result = send_panel_command(
            port,
            "secret-token",
            "echo",
            serde_json::json!({ "language": "ko" }),
        )
        .unwrap();
        assert_eq!(result, serde_json::json!({ "language": "ko" }));
    }

    #[test]
    fn batched_snapshot_reuses_single_connection_and_includes_file_share() {
        let port = spawn_mock_panel("batch-token");
        let snapshot = fetch_batched_snapshot(port, "batch-token").unwrap();
        assert_eq!(snapshot["runtime"]["connected"], serde_json::json!(true));
        assert_eq!(snapshot["controlPort"], serde_json::json!(7777));
        assert_eq!(snapshot["screenPermission"], serde_json::Value::Null);
        assert_eq!(snapshot["inputPermission"], serde_json::json!(false));
        assert_eq!(snapshot["fileShareEnabled"], serde_json::json!(true));
        assert_eq!(
            snapshot["shareQueue"][0]["queueId"],
            serde_json::json!("q1")
        );
        assert_eq!(
            snapshot["inputRequests"][0]["session"],
            serde_json::json!(7)
        );
        assert_eq!(
            snapshot["sources"][0]["sourceId"],
            serde_json::json!("dp-1")
        );
        assert_eq!(snapshot["partialErrors"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn panel_request_fails_cleanly_on_wrong_token() {
        let port = spawn_mock_panel("expected-token");
        let error = send_panel_command(
            port,
            "wrong-token",
            "get_control_port",
            serde_json::Value::Null,
        )
        .unwrap_err();
        assert!(error.to_string().contains("closed the panel connection"));
    }

    #[test]
    fn panel_request_rejects_control_characters_in_command() {
        let error = send_panel_command(
            7777,
            "tok",
            "get_status\n{\"id\":2}",
            serde_json::Value::Null,
        )
        .unwrap_err();
        assert!(error.to_string().contains("Invalid panel command"));
    }

    #[test]
    fn viewer_store_persists_and_rejects_symlinks_with_nofollow() {
        let dir = tempfile::tempdir().unwrap();
        let store = dir.path().join("computers.json");
        assert!(read_computers(&store).unwrap().is_empty());

        let first = SavedComputer {
            name: "Studio Linux".into(),
            host: "192.168.1.20".into(),
            port: 7777,
        };
        write_computers(&store, std::slice::from_ref(&first)).unwrap();
        assert_eq!(read_computers(&store).unwrap(), vec![first]);

        let linked = dir.path().join("linked.json");
        symlink(&store, &linked).unwrap();
        assert!(read_computers(&linked).is_err());
    }

    #[test]
    fn probe_computer_detects_live_loopback_listener() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let output = leftcar_probe_computer(ProbeComputerInput {
            host: "127.0.0.1".into(),
            port: port as u32,
        })
        .unwrap();
        assert!(output.reachable);
        assert!(output.error.is_empty());
    }
}
