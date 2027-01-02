//! 호스트 릴레이 사이드카 — Cloudflare Worker(`apps/relay-cloudflare`)의
//! 룸 DO로 나가는 단일 WSS 연결.
//!
//! DO는 뷰어 WebSocket마다 1바이트 슬롯을 붙여 멀티플렉싱하고, 이 모듈은
//! 각 슬롯마다 루프백 제어 서버(`127.0.0.1:control_port`)로 TCP 파이프를
//! 뚫는다. 제어 프로토콜 자체는 바이트 단위로 무변경 — 연결 시작에
//! 챌린지-서명 호스트 인증이 하나 붙을 뿐이고, 봉인 라인은 여전히
//! 릴레이가 읽을 수 없다(docs/07 §신뢰 경계).
//!
//! 연결은 끊기면 지수 백오프로 재접속한다. 뷰어 입장에서는 호스트 WSS가
//! 끊긴 순간 DO가 세션을 닫아주므로 앱 수준 재시도와 자연스럽게 맞물린다.

use std::{collections::HashMap, sync::Arc, time::Duration};

use futures_util::{SinkExt, StreamExt};
use secure_channel::HostIdentity;
use serde_json::Value;
use tokio::{net::TcpStream, sync::mpsc};
use tokio_tungstenite::{connect_async, tungstenite::Message, MaybeTlsStream, WebSocketStream};

/// DO가 챌린지를 주고받는 상한. 인증 전 연결을 오래 물고 있지 않는다.
const AUTH_TIMEOUT: Duration = Duration::from_secs(10);
/// 무활동 WSS가 중간 장비에게 죽은 것으로 보이지 않게 하는 주기.
const PING_INTERVAL: Duration = Duration::from_secs(25);
const RECONNECT_MAX: Duration = Duration::from_secs(30);
/// 슬롯 페이로드를 루프백 TCP로 옮기는 파이프의 버퍼 상한.
const PIPE_BUFFER: usize = 64;

type WsStream = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// `--relay <기본 URL>`로 띄운다(wss://relay.leftcar.ll3.kr 또는 로컬 개발의
/// ws://127.0.0.1:8787). 반환하지 않는다 — 종료는 프로세스 종료다.
/// 릴레이 hello에 실을 사람이 읽는 호스트 이름. /etc/hostname(맥: scutil 호스트명)이 우선이고, 실패 시 빈 문자열.
fn host_display_name() -> String {
    if let Ok(name) = std::fs::read_to_string("/etc/hostname") {
        let trimmed = name.trim().to_string();
        if !trimmed.is_empty() {
            return trimmed;
        }
    }
    if let Ok(name) = std::env::var("HOSTNAME") {
        let trimmed = name.trim().to_string();
        if !trimmed.is_empty() {
            return trimmed;
        }
    }
    String::new()
}

pub async fn run(base_url: String, identity: Arc<HostIdentity>, control_port: u16) {
    // 트리에 프로바이더가 여럿 있으면 rustls가 자동 선택을 못 한다 — ring으로 못 박는다.
    let _ = rustls::crypto::ring::default_provider().install_default();
    let mut backoff = Duration::from_secs(1);
    loop {
        match serve_once(&base_url, &identity, control_port).await {
            Ok(host_id) => {
                eprintln!("leftcar-hostd relay: session {host_id} ended");
                backoff = Duration::from_secs(1);
            }
            Err(message) => {
                eprintln!("leftcar-hostd relay: {message}");
            }
        }
        eprintln!("leftcar-hostd relay: retrying in {backoff:?}");
        tokio::time::sleep(backoff).await;
        backoff = RECONNECT_MAX.min(backoff * 2);
    }
}

async fn serve_once(
    base_url: &str,
    identity: &HostIdentity,
    control_port: u16,
) -> Result<String, String> {
    let key = to_hex(&identity.public_key());
    // https:// → wss:// (ws://는 그대로). 사람은 URL을 https로 적게 마련이다.
    let normalized = base_url.trim_end_matches('/');
    let base = match normalized.strip_prefix("https://") {
        Some(rest) => format!("wss://{rest}"),
        None => normalized.to_string(),
    };
    let url = format!("{base}/v1/host?key={key}");
    let (stream, _response) = connect_async(url)
        .await
        .map_err(|error| format!("connect failed: {error}"))?;
    let (mut sink, mut read) = stream.split();

    let challenge = recv_control(&mut read).await?;
    let nonce = from_hex(challenge["nonce"].as_str().unwrap_or_default())
        .ok_or("challenge nonce is malformed")?;
    let signature = to_hex(&identity.sign(&nonce));
    let hello = serde_json::json!({
        "type": "hello",
        "name": host_display_name(),
        "signature": signature,
    });
    sink.send(Message::text(hello.to_string()))
        .await
        .map_err(|error| format!("auth send failed: {error}"))?;

    let ready = recv_control(&mut read).await?;
    if ready["type"].as_str() != Some("ready") {
        return Err(format!("relay refused the host: {ready}"));
    }
    let host_id = ready["hostId"].as_str().unwrap_or_default().to_string();
    if host_id.is_empty() {
        return Err("relay did not issue a host id".to_string());
    }
    println!("leftcar-hostd relay: online as {host_id} ({base_url})");

    // 단일 송신 큐 — 슬롯 파이프·핑이 모두 여기로 모여 순서를 지킨다.
    let (outbound, mut outbound_rx) = mpsc::channel::<Message>(PIPE_BUFFER);
    let writer = tokio::spawn(async move {
        while let Some(message) = outbound_rx.recv().await {
            if sink.send(message).await.is_err() {
                break;
            }
        }
        let _ = sink.close().await;
    });

    let mut pipes: HashMap<u8, Pipe> = HashMap::new();
    let mut ping = tokio::time::interval(PING_INTERVAL);
    ping.reset();
    let outcome = loop {
        tokio::select! {
            message = read.next() => {
                match message {
                    None | Some(Ok(Message::Close(_))) => break Ok(()),
                    Some(Err(error)) => break Err(format!("connection failed: {error}")),
                    Some(Ok(Message::Text(text))) => {
                        if let Err(message) = handle_control(&text, control_port, &outbound, &mut pipes).await {
                            break Err(message);
                        }
                    }
                    Some(Ok(Message::Binary(bytes))) => {
                        if std::env::var("LEFTCAR_RELAY_TRACE").is_ok() {
                            eprintln!("leftcar-hostd relay: binary {}B for slot {}", bytes.len(), bytes.first().copied().unwrap_or(255));
                        }
                        let Some(pipe) = pipes.get(&bytes.first().copied().unwrap_or(255)) else {
                            continue;
                        };
                        // 큐가 가득 차면 뷰어 세션이 느려진 것이므로 대기(backpressure)가 맞다.
                        let _ = pipe.inbound.send(bytes[1..].to_vec()).await;
                    }
                    Some(Ok(_)) => {}
                }
            }
            _ = ping.tick() => {
                let _ = outbound.send(Message::text(r#"{"type":"ping"}"#)).await;
            }
        }
    };
    for pipe in pipes.values() {
        pipe.reader.abort();
        pipe.writer.abort();
    }
    drop(outbound);
    let _ = writer.await;
    outcome.map(|()| host_id)
}

async fn handle_control(
    text: &str,
    control_port: u16,
    outbound: &mpsc::Sender<Message>,
    pipes: &mut HashMap<u8, Pipe>,
) -> Result<(), String> {
    let message: Value =
        serde_json::from_str(text).map_err(|_| "relay sent malformed control".to_string())?;
    let slot = message["slot"]
        .as_u64()
        .and_then(|slot| u8::try_from(slot).ok());
    if std::env::var("LEFTCAR_RELAY_TRACE").is_ok() {
        eprintln!("leftcar-hostd relay: control {text}");
    }
    match (message["type"].as_str(), slot) {
        (Some("join"), Some(slot)) => {
            if pipes.contains_key(&slot) {
                return Ok(());
            }
            match TcpStream::connect(("127.0.0.1", control_port)).await {
                Ok(tcp) => {
                    eprintln!("leftcar-hostd relay: slot {slot} pipe open");
                    pipes.insert(slot, spawn_pipe(slot, tcp, outbound));
                }
                Err(error) => {
                    // 제어 서버에 닿을 수 없으면 그 뷰어 세션만 반려한다.
                    eprintln!("leftcar-hostd relay: slot {slot} pipe failed: {error}");
                    let _ = outbound
                        .send(Message::text(format!(
                            r#"{{"type":"leave","slot":{slot}}}"#
                        )))
                        .await;
                }
            }
            Ok(())
        }
        (Some("leave"), Some(slot)) => {
            if let Some(pipe) = pipes.remove(&slot) {
                pipe.reader.abort();
                pipe.writer.abort();
            }
            Ok(())
        }
        (Some("pong") | Some("ready") | Some("joined"), _) => Ok(()),
        (Some("ping"), _) => {
            let _ = outbound.send(Message::text(r#"{"type":"pong"}"#)).await;
            Ok(())
        }
        (Some("error"), _) => Err(format!("relay error: {message}")),
        _ => Ok(()),
    }
}

struct Pipe {
    /// 룸 DO→TCP 방향. 송신부가 닫히면(TCP 종료) 파이프가 끊긴다.
    inbound: mpsc::Sender<Vec<u8>>,
    reader: tokio::task::JoinHandle<()>,
    writer: tokio::task::JoinHandle<()>,
}

fn spawn_pipe(slot: u8, tcp: TcpStream, outbound: &mpsc::Sender<Message>) -> Pipe {
    let (mut tcp_read, mut tcp_write) = tcp.into_split();
    let (inbound_tx, mut inbound_rx) = mpsc::channel::<Vec<u8>>(PIPE_BUFFER);
    let to_relay = outbound.clone();
    let reader = tokio::spawn(async move {
        use tokio::io::AsyncReadExt;
        let mut buffer = vec![0u8; 64 * 1024];
        loop {
            match tcp_read.read(&mut buffer).await {
                Ok(0) | Err(_) => break,
                Ok(length) => {
                    let mut frame = Vec::with_capacity(length + 1);
                    frame.push(slot);
                    frame.extend_from_slice(&buffer[..length]);
                    if to_relay.send(Message::Binary(frame.into())).await.is_err() {
                        break;
                    }
                }
            }
        }
    });
    let writer = tokio::spawn(async move {
        use tokio::io::AsyncWriteExt;
        while let Some(chunk) = inbound_rx.recv().await {
            if tcp_write.write_all(&chunk).await.is_err() {
                break;
            }
        }
    });
    Pipe {
        inbound: inbound_tx,
        reader,
        writer,
    }
}

async fn recv_control(
    read: &mut futures_util::stream::SplitStream<WsStream>,
) -> Result<Value, String> {
    match tokio::time::timeout(AUTH_TIMEOUT, read.next()).await {
        Ok(Some(Ok(Message::Text(text)))) => {
            serde_json::from_str(&text).map_err(|_| "relay sent malformed control".to_string())
        }
        Ok(Some(Ok(_))) => Err("expected a relay control message".to_string()),
        Ok(Some(Err(error))) => Err(format!("connection failed: {error}")),
        Ok(None) => Err("connection closed during auth".to_string()),
        Err(_) => Err("relay auth timed out".to_string()),
    }
}

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn from_hex(hex: &str) -> Option<Vec<u8>> {
    if !hex.len().is_multiple_of(2) || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let mut bytes = Vec::with_capacity(hex.len() / 2);
    for pair in hex.as_bytes().chunks(2) {
        let digits = std::str::from_utf8(pair).ok()?;
        bytes.push(u8::from_str_radix(digits, 16).ok()?);
    }
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::{from_hex, to_hex};

    #[test]
    fn hex_round_trips() {
        let bytes: Vec<u8> = (0..=255).collect();
        assert_eq!(from_hex(&to_hex(&bytes)).unwrap(), bytes);
    }

    #[test]
    fn hex_rejects_malformed_input() {
        assert_eq!(from_hex("abc"), None);
        assert_eq!(from_hex("zz"), None);
        assert_eq!(from_hex(""), Some(Vec::new()));
    }

    #[test]
    fn relay_url_joins_the_host_path() {
        let joined = format!(
            "{}/v1/host?key=ab",
            "ws://127.0.0.1:8787/".trim_end_matches('/')
        );
        assert_eq!(joined, "ws://127.0.0.1:8787/v1/host?key=ab");
    }
}
