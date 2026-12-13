use serde::Deserialize;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const MAX_RESPONSE_BYTES: usize = 8 * 1024 * 1024;
const IO_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredPanel {
    pub port: u16,
    pub token: String,
    pub token_file: PathBuf,
    pub port_file: PathBuf,
}

fn default_runtime_dir() -> PathBuf {
    if let Ok(xdg) = std::env::var("XDG_RUNTIME_DIR")
        && !xdg.trim().is_empty()
    {
        return PathBuf::from(xdg).join("leftcar");
    }
    #[cfg(target_os = "macos")]
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home)
            .join("Library")
            .join("Application Support")
            .join("Leftcar");
    }
    #[cfg(target_os = "windows")]
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        return PathBuf::from(local).join("Leftcar");
    }
    std::env::temp_dir().join("leftcar")
}

pub fn default_panel_files() -> (PathBuf, PathBuf) {
    let dir = default_runtime_dir();
    let token_file = std::env::var("LEFTCAR_PANEL_TOKEN_FILE")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| dir.join("panel-token"));
    let port_file = std::env::var("LEFTCAR_PANEL_PORT_FILE")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| dir.join("panel-port"));
    (token_file, port_file)
}

pub fn discover_panel(token_file: &Path, port_file: &Path) -> Result<DiscoveredPanel, String> {
    let token = std::fs::read_to_string(token_file)
        .map_err(|error| {
            format!(
                "Cannot read panel token {}: {error} (is leftcar-hostd running?)",
                token_file.display()
            )
        })?
        .trim()
        .to_string();
    if token.is_empty() {
        return Err(format!("Panel token file {} is empty", token_file.display()));
    }
    let port_raw = std::fs::read_to_string(port_file).map_err(|error| {
        format!(
            "Cannot read panel port {}: {error} (is leftcar-hostd running?)",
            port_file.display()
        )
    })?;
    let port = port_raw.trim().parse::<u16>().map_err(|error| {
        format!(
            "Invalid panel port in {}: {error}",
            port_file.display()
        )
    })?;
    if port == 0 {
        return Err(format!("Panel port in {} cannot be 0", port_file.display()));
    }
    Ok(DiscoveredPanel {
        port,
        token,
        token_file: token_file.to_path_buf(),
        port_file: port_file.to_path_buf(),
    })
}

fn read_capped_line(
    reader: &mut BufReader<TcpStream>,
    out: &mut Vec<u8>,
    max_bytes: usize,
) -> Result<usize, String> {
    out.clear();
    let mut limited = reader.take((max_bytes + 1) as u64);
    let read = limited
        .read_until(b'\n', out)
        .map_err(|error| format!("Panel response read failed: {error}"))?;
    if read > max_bytes {
        return Err(format!("Panel response exceeded {max_bytes} byte limit"));
    }
    Ok(read)
}

pub struct PanelConnection {
    writer: TcpStream,
    reader: BufReader<TcpStream>,
    next_id: u64,
}

impl PanelConnection {
    pub fn connect(port: u16, token: &str) -> Result<Self, String> {
        let stream = TcpStream::connect(("127.0.0.1", port))
            .map_err(|error| format!("Failed to connect to host panel port {port}: {error}"))?;
        let _ = stream.set_nodelay(true);
        let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
        let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
        let writer = stream
            .try_clone()
            .map_err(|error| format!("Failed to clone panel stream: {error}"))?;
        let mut conn = Self {
            writer,
            reader: BufReader::new(stream),
            next_id: 1,
        };
        conn.writer
            .write_all(token.as_bytes())
            .and_then(|_| conn.writer.write_all(b"\n"))
            .and_then(|_| conn.writer.flush())
            .map_err(|error| format!("Panel auth send failed: {error}"))?;
        Ok(conn)
    }

    pub fn call(
        &mut self,
        command: &str,
        args: serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1);
        let request = serde_json::json!({
            "id": id,
            "command": command,
            "args": args,
        });
        let line = request.to_string();
        self.writer
            .write_all(line.as_bytes())
            .and_then(|_| self.writer.write_all(b"\n"))
            .and_then(|_| self.writer.flush())
            .map_err(|error| format!("Panel request send failed: {error}"))?;

        let mut raw = Vec::new();
        let read = read_capped_line(&mut self.reader, &mut raw, MAX_RESPONSE_BYTES)?;
        if read == 0 {
            return Err(
                "Panel closed connection (token mismatch or host restarted)".to_string(),
            );
        }

        #[derive(Deserialize)]
        struct PanelResponse {
            ok: bool,
            #[serde(default)]
            result: serde_json::Value,
            #[serde(default)]
            error: String,
        }

        let response: PanelResponse = serde_json::from_slice(&raw)
            .map_err(|error| format!("Panel response parse failed: {error}"))?;
        if response.ok {
            Ok(response.result)
        } else if response.error.is_empty() {
            Err(format!("Panel command '{command}' failed"))
        } else {
            Err(response.error)
        }
    }
}

pub struct PanelPool {
    conn: Mutex<Option<PanelConnection>>,
}

impl PanelPool {
    pub const fn new() -> Self {
        Self {
            conn: Mutex::new(None),
        }
    }

    pub fn call(
        &self,
        command: &str,
        args: serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        let mut guard = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(conn) = guard.as_mut() {
            match conn.call(command, args.clone()) {
                Ok(value) => return Ok(value),
                Err(error) if is_reconnectable(&error) => {
                    *guard = None;
                }
                Err(error) => return Err(error),
            }
        }
        let (token_file, port_file) = default_panel_files();
        let endpoint = discover_panel(&token_file, &port_file)?;
        let mut conn = PanelConnection::connect(endpoint.port, &endpoint.token)?;
        let result = conn.call(command, args);
        if result.is_ok() {
            *guard = Some(conn);
        }
        result
    }
}

fn is_reconnectable(error: &str) -> bool {
    error.contains("closed connection")
        || error.contains("Broken pipe")
        || error.contains("Connection reset")
        || error.contains("send failed")
        || error.contains("read failed")
}

pub fn start_hostd_sidecar(binary_override: Option<&str>) -> Result<DiscoveredPanel, String> {
    let (token_file, port_file) = default_panel_files();
    if let Ok(existing) = discover_panel(&token_file, &port_file)
        && PanelConnection::connect(existing.port, &existing.token).is_ok()
    {
        return Ok(existing);
    }

    let binary = binary_override
        .map(PathBuf::from)
        .or_else(find_hostd_binary)
        .ok_or_else(|| {
            "Could not find leftcar-hostd binary. Build it with `cargo build --manifest-path apps/host-desktop/src-tauri/Cargo.toml --bin leftcar-hostd`."
                .to_string()
        })?;

    if let Some(parent) = token_file.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    Command::new(&binary)
        .arg("--panel-token-file")
        .arg(&token_file)
        .arg("--panel-port-file")
        .arg(&port_file)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("Failed to spawn {}: {error}", binary.display()))?;

    let deadline = Instant::now() + Duration::from_secs(6);
    while Instant::now() < deadline {
        if let Ok(endpoint) = discover_panel(&token_file, &port_file)
            && PanelConnection::connect(endpoint.port, &endpoint.token).is_ok()
        {
            return Ok(endpoint);
        }
        std::thread::sleep(Duration::from_millis(120));
    }
    Err("Timed out waiting for leftcar-hostd panel listener".to_string())
}

fn find_hostd_binary() -> Option<PathBuf> {
    if let Ok(path) = std::env::var("LEFTCAR_HOSTD_BIN")
        && !path.trim().is_empty()
    {
        let p = PathBuf::from(path);
        if p.is_file() {
            return Some(p);
        }
    }
    let bin_name = if cfg!(target_os = "windows") {
        "leftcar-hostd.exe"
    } else {
        "leftcar-hostd"
    };
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let sibling = dir.join(bin_name);
        if sibling.is_file() {
            return Some(sibling);
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        for candidate in [
            cwd.join("apps/host-desktop/src-tauri/target/release").join(bin_name),
            cwd.join("apps/host-desktop/src-tauri/target/debug").join(bin_name),
            cwd.join("../host-desktop/src-tauri/target/release").join(bin_name),
            cwd.join("../host-desktop/src-tauri/target/debug").join(bin_name),
        ] {
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn panel_connection_authenticates_and_calls_command() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = listener.local_addr().unwrap().port();
        let token = "secret-test-token-1234";

        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut auth = String::new();
            reader.read_line(&mut auth).unwrap();
            assert_eq!(auth.trim(), token);

            let mut req = String::new();
            reader.read_line(&mut req).unwrap();
            let parsed: serde_json::Value = serde_json::from_str(&req).unwrap();
            assert_eq!(parsed["command"], "get_control_port");
            let reply = serde_json::json!({
                "id": parsed["id"],
                "ok": true,
                "result": 7777
            });
            writeln!(stream, "{reply}").unwrap();
            stream.flush().unwrap();
        });

        let mut client = PanelConnection::connect(port, token).unwrap();
        let result = client
            .call("get_control_port", serde_json::Value::Null)
            .unwrap();
        assert_eq!(result, serde_json::json!(7777));
        server.join().unwrap();
    }

    #[test]
    fn panel_connection_surfaces_command_error() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = listener.local_addr().unwrap().port();

        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            line.clear();
            reader.read_line(&mut line).unwrap();
            writeln!(stream, r#"{{"id":1,"ok":false,"error":"permission denied"}}"#).unwrap();
            stream.flush().unwrap();
        });

        let mut client = PanelConnection::connect(port, "tok").unwrap();
        let err = client
            .call("set_privacy_curtain", serde_json::json!({ "enabled": true }))
            .unwrap_err();
        assert_eq!(err, "permission denied");
        server.join().unwrap();
    }

    #[test]
    fn discover_panel_reads_port_and_token_files() {
        let dir = std::env::temp_dir().join(format!(
            "leftcar-nsh-panel-test-{}",
            std::process::id()
        ));
        let _ = std::fs::create_dir_all(&dir);
        let token_file = dir.join("panel-token");
        let port_file = dir.join("panel-port");
        std::fs::write(&token_file, "abc123\n").unwrap();
        std::fs::write(&port_file, "43210\n").unwrap();

        let discovered = discover_panel(&token_file, &port_file).unwrap();
        assert_eq!(discovered.port, 43210);
        assert_eq!(discovered.token, "abc123");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
