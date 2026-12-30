// language: Rust, file: src/ipc.rs, target: soberano-audiod-rs
// JSON-RPC 2.0 over a Unix domain socket, newline-delimited JSON, 0600 + SO_PEERCRED.
// `events.subscribe` upgrades a connection into a server-push notification stream.

use crate::coordinator::CoordRequest;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::unix::{OwnedReadHalf, OwnedWriteHalf};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::{broadcast, mpsc, oneshot, watch};

pub const MAX_LINE_BYTES: usize = 1_048_576;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RpcError {
    pub code: i32,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

impl RpcError {
    pub fn new(code: i32, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            data: None,
        }
    }
    pub fn parse_error(message: impl Into<String>) -> Self {
        Self::new(-32700, message)
    }
    pub fn invalid_request(message: impl Into<String>) -> Self {
        Self::new(-32600, message)
    }
    pub fn method_not_found(message: impl Into<String>) -> Self {
        Self::new(-32601, message)
    }
    pub fn invalid_params(message: impl Into<String>) -> Self {
        Self::new(-32602, message)
    }
    pub fn app(message: impl Into<String>) -> Self {
        Self::new(-32000, message)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RpcRequest {
    pub jsonrpc: String,
    #[serde(default)]
    pub id: Option<Value>,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RpcResponse {
    pub jsonrpc: String,
    pub id: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<RpcError>,
}

impl RpcResponse {
    fn ok(id: Value, result: Value) -> Self {
        Self {
            jsonrpc: "2.0".to_string(),
            id,
            result: Some(result),
            error: None,
        }
    }
    fn err(id: Value, error: RpcError) -> Self {
        Self {
            jsonrpc: "2.0".to_string(),
            id,
            result: None,
            error: Some(error),
        }
    }
}

/// Bind the Unix socket with 0600 permissions inside a verified 0700 runtime dir,
/// replacing only a stale socket file (never an arbitrary file or symlink).
pub fn bind_socket(path: &Path) -> std::io::Result<UnixListener> {
    crate::store::prepare_socket_dir(path)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::PermissionDenied, e.to_string()))?;
    if let Ok(meta) = std::fs::symlink_metadata(path) {
        // Only remove if it is actually a socket; never delete an arbitrary file or symlink.
        use std::os::unix::fs::FileTypeExt;
        if !meta.file_type().is_symlink() && meta.file_type().is_socket() {
            std::fs::remove_file(path)?;
        } else {
            return Err(std::io::Error::new(
                std::io::ErrorKind::AlreadyExists,
                format!("{} exists and is not a socket", path.display()),
            ));
        }
    }
    let listener = UnixListener::bind(path)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    Ok(listener)
}

async fn write_line(writer: &mut OwnedWriteHalf, value: &Value) -> std::io::Result<()> {
    let mut line = serde_json::to_vec(value).map_err(|e| {
        log::error!("failed to serialize IPC JSON payload: {e}");
        std::io::Error::new(std::io::ErrorKind::InvalidData, format!("serialize IPC JSON: {e}"))
    })?;
    line.push(b'\n');
    writer.write_all(&line).await?;
    writer.flush().await
}

#[derive(Debug, PartialEq, Eq)]
pub enum LineRead {
    Eof,
    Line(String),
    TooLong,
}

/// Incrementally read a newline-delimited UTF-8 line enforcing `max` bytes BEFORE allocating beyond the cap.
pub async fn read_line_bounded<R: tokio::io::AsyncRead + Unpin>(
    reader: &mut BufReader<R>,
    max: usize,
) -> std::io::Result<LineRead> {
    let mut buf: Vec<u8> = Vec::new();
    loop {
        let available = reader.fill_buf().await?;
        if available.is_empty() {
            if buf.is_empty() {
                return Ok(LineRead::Eof);
            }
            return Ok(LineRead::Line(String::from_utf8_lossy(&buf).into_owned()));
        }
        if let Some(pos) = available.iter().position(|&b| b == b'\n') {
            let chunk_len = pos + 1;
            if buf.len().saturating_add(chunk_len) > max {
                reader.consume(chunk_len);
                return Ok(LineRead::TooLong);
            }
            buf.extend_from_slice(&available[..chunk_len]);
            reader.consume(chunk_len);
            return Ok(LineRead::Line(String::from_utf8_lossy(&buf).into_owned()));
        }
        let avail_len = available.len();
        if buf.len().saturating_add(avail_len) > max {
            let take = max.saturating_sub(buf.len());
            reader.consume(take.min(avail_len));
            return Ok(LineRead::TooLong);
        }
        buf.extend_from_slice(available);
        reader.consume(avail_len);
    }
}

async fn handle_connection(
    stream: UnixStream,
    cmd_tx: mpsc::Sender<CoordRequest>,
    events_tx: broadcast::Sender<Value>,
) {
    let uid = unsafe { libc::geteuid() };
    match stream.peer_cred() {
        Ok(cred) if cred.uid() == uid => {}
        Ok(cred) => {
            log::warn!("rejecting IPC peer with uid {} (expected {uid})", cred.uid());
            return;
        }
        Err(e) => {
            log::warn!("peer_cred failed: {e}");
            return;
        }
    }
    let (read_half, mut write_half) = stream.into_split();
    let mut reader = BufReader::new(read_half);
    loop {
        let line = match read_line_bounded(&mut reader, MAX_LINE_BYTES).await {
            Ok(LineRead::Eof) => return,
            Ok(LineRead::TooLong) => {
                log::warn!("closing IPC connection: incoming line exceeded MAX_LINE_BYTES ({MAX_LINE_BYTES})");
                let resp = RpcResponse::err(Value::Null, RpcError::invalid_request("line too long"));
                if let Ok(val) = serde_json::to_value(&resp) {
                    let _ = write_line(&mut write_half, &val).await;
                }
                return;
            }
            Ok(LineRead::Line(l)) => l,
            Err(e) => {
                log::debug!("ipc read: {e}");
                return;
            }
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let req: RpcRequest = match serde_json::from_str(trimmed) {
            Ok(r) => r,
            Err(e) => {
                let resp = RpcResponse::err(
                    Value::Null,
                    RpcError::parse_error(format!("invalid JSON-RPC request: {e}")),
                );
                let _ = write_line(&mut write_half, &serde_json::to_value(&resp).unwrap_or(Value::Null)).await;
                continue;
            }
        };
        if req.jsonrpc != "2.0" {
            let resp = RpcResponse::err(
                req.id.unwrap_or(Value::Null),
                RpcError::invalid_request("jsonrpc must be \"2.0\""),
            );
            let _ = write_line(&mut write_half, &serde_json::to_value(&resp).unwrap_or(Value::Null)).await;
            continue;
        }
        let id = req.id.clone().unwrap_or(Value::Null);
        if req.method == "events.subscribe" {
            let mut events_rx = events_tx.subscribe();
            let resp = RpcResponse::ok(id, json!({ "subscribed": true }));
            if write_line(&mut write_half, &serde_json::to_value(&resp).unwrap_or(Value::Null))
                .await
                .is_err()
            {
                return;
            }
            loop {
                match events_rx.recv().await {
                    Ok(event) => {
                        if write_line(&mut write_half, &event).await.is_err() {
                            return;
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(skipped)) => {
                        let notice = json!({
                            "jsonrpc": "2.0",
                            "method": "events.lagged",
                            "params": { "skipped": skipped }
                        });
                        if write_line(&mut write_half, &notice).await.is_err() {
                            return;
                        }
                    }
                    Err(broadcast::error::RecvError::Closed) => return,
                }
            }
        }
        // Regular request: forward to the coordinator and wait for its reply.
        let (reply_tx, reply_rx) = oneshot::channel();
        let cmd = CoordRequest {
            method: req.method.clone(),
            params: req.params,
            reply: reply_tx,
        };
        if cmd_tx.send(cmd).await.is_err() {
            let resp = RpcResponse::err(id, RpcError::app("daemon coordinator is stopping"));
            let _ = write_line(&mut write_half, &serde_json::to_value(&resp).unwrap_or(Value::Null)).await;
            return;
        }
        let response = match reply_rx.await {
            Ok(Ok(result)) => RpcResponse::ok(id, result),
            Ok(Err(err)) => RpcResponse::err(id, err),
            Err(_) => RpcResponse::err(id, RpcError::app("coordinator dropped the request")),
        };
        if req.id.is_none() {
            // Notification: no response expected.
            continue;
        }
        if write_line(&mut write_half, &serde_json::to_value(&response).unwrap_or(Value::Null))
            .await
            .is_err()
        {
            return;
        }
    }
}

pub async fn serve(
    listener: UnixListener,
    cmd_tx: mpsc::Sender<CoordRequest>,
    events_tx: broadcast::Sender<Value>,
    mut shutdown: watch::Receiver<bool>,
) {
    loop {
        tokio::select! {
            accepted = listener.accept() => {
                match accepted {
                    Ok((stream, _addr)) => {
                        let tx = cmd_tx.clone();
                        let ev = events_tx.clone();
                        tokio::spawn(async move {
                            handle_connection(stream, tx, ev).await;
                        });
                    }
                    Err(e) => {
                        log::warn!("ipc accept: {e}");
                        tokio::time::sleep(Duration::from_millis(50)).await;
                    }
                }
            }
            changed = shutdown.changed() => {
                if changed.is_err() || *shutdown.borrow() {
                    break;
                }
            }
        }
    }
    log::info!("IPC server stopped");
}

// ----- client helpers (CLI, GUI, tests) -----

pub fn socket_path_from_env() -> std::path::PathBuf {
    crate::store::runtime_dir_from_env().join("soberano-audiod.sock")
}

fn offline_error(socket: &Path, err: &dyn std::fmt::Display) -> String {
    format!("daemon offline (socket {}): {err}", socket.display())
}

pub async fn rpc_call(socket: &Path, method: &str, params: Value) -> Result<Value, String> {
    let connect = tokio::time::timeout(Duration::from_secs(5), UnixStream::connect(socket))
        .await
        .map_err(|_| format!("daemon timeout connecting to {}", socket.display()))?
        .map_err(|e| offline_error(socket, &e))?;
    let (read_half, mut write_half) = connect.into_split();
    let req = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": method,
        "params": params,
    });
    let mut line = serde_json::to_vec(&req).map_err(|e| format!("encode request: {e}"))?;
    line.push(b'\n');
    write_half
        .write_all(&line)
        .await
        .map_err(|e| format!("write request: {e}"))?;
    write_half
        .flush()
        .await
        .map_err(|e| format!("flush request: {e}"))?;
    let mut reader = BufReader::new(read_half);
    let resp_line = match tokio::time::timeout(
        Duration::from_secs(30),
        read_line_bounded(&mut reader, MAX_LINE_BYTES),
    )
    .await
    .map_err(|_| "daemon timeout waiting for response".to_string())?
    .map_err(|e| format!("read response: {e}"))?
    {
        LineRead::Eof => return Err("daemon closed the connection without a response".to_string()),
        LineRead::TooLong => return Err(format!("daemon response exceeded {MAX_LINE_BYTES} bytes")),
        LineRead::Line(l) => l,
    };
    let resp: RpcResponse =
        serde_json::from_str(resp_line.trim()).map_err(|e| format!("decode response: {e}"))?;
    if let Some(err) = resp.error {
        return Err(format!("{} (code {})", err.message, err.code));
    }
    Ok(resp.result.unwrap_or(Value::Null))
}

pub struct EventStream {
    reader: BufReader<OwnedReadHalf>,
    _write_half: OwnedWriteHalf,
}

impl EventStream {
    /// Returns the next notification; `Ok(None)` on EOF.
    pub async fn next_event(&mut self) -> Result<Option<Value>, String> {
        let line = match read_line_bounded(&mut self.reader, MAX_LINE_BYTES)
            .await
            .map_err(|e| format!("read event: {e}"))?
        {
            LineRead::Eof => return Ok(None),
            LineRead::TooLong => return Err(format!("event line exceeded {MAX_LINE_BYTES} bytes")),
            LineRead::Line(l) => l,
        };
        let v: Value =
            serde_json::from_str(line.trim()).map_err(|e| format!("decode event: {e}"))?;
        Ok(Some(v))
    }
}

pub async fn subscribe(socket: &Path) -> Result<EventStream, String> {
    let connect = tokio::time::timeout(Duration::from_secs(5), UnixStream::connect(socket))
        .await
        .map_err(|_| format!("daemon timeout connecting to {}", socket.display()))?
        .map_err(|e| offline_error(socket, &e))?;
    let (read_half, mut write_half) = connect.into_split();
    let req = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "events.subscribe",
        "params": {},
    });
    let mut line = serde_json::to_vec(&req).map_err(|e| format!("encode request: {e}"))?;
    line.push(b'\n');
    write_half
        .write_all(&line)
        .await
        .map_err(|e| format!("write subscribe: {e}"))?;
    write_half
        .flush()
        .await
        .map_err(|e| format!("flush subscribe: {e}"))?;
    let mut reader = BufReader::new(read_half);
    let resp_line = match tokio::time::timeout(
        Duration::from_secs(5),
        read_line_bounded(&mut reader, MAX_LINE_BYTES),
    )
    .await
    .map_err(|_| "daemon timeout waiting for subscribe ack".to_string())?
    .map_err(|e| format!("read subscribe ack: {e}"))?
    {
        LineRead::Eof => return Err("daemon closed the connection before subscribe ack".to_string()),
        LineRead::TooLong => {
            return Err(format!("subscribe ack exceeded {MAX_LINE_BYTES} bytes"))
        }
        LineRead::Line(l) => l,
    };
    let resp: RpcResponse =
        serde_json::from_str(resp_line.trim()).map_err(|e| format!("decode subscribe ack: {e}"))?;
    if let Some(err) = resp.error {
        return Err(format!("subscribe failed: {}", err.message));
    }
    Ok(EventStream {
        reader,
        _write_half: write_half,
    })
}

/// Convenience wrapper used by the daemon: spawn the coordinator and the IPC server.
pub async fn spawn_ipc_server(
    socket: &Path,
    cmd_tx: mpsc::Sender<CoordRequest>,
    events_tx: broadcast::Sender<Value>,
    shutdown: watch::Receiver<bool>,
) -> std::io::Result<tokio::task::JoinHandle<()>> {
    let listener = bind_socket(socket)?;
    let _ = Arc::new(());
    let socket = socket.to_path_buf();
    let handle = tokio::spawn(async move {
        serve(listener, cmd_tx, events_tx, shutdown).await;
        let _ = std::fs::remove_file(&socket);
    });
    Ok(handle)
}

/// Read one line with a size cap from any async reader (used by tests).
pub async fn read_line_capped<R: tokio::io::AsyncRead + Unpin>(
    reader: &mut BufReader<R>,
    max: usize,
) -> std::io::Result<String> {
    let mut buf = Vec::new();
    let mut byte = [0u8; 1];
    loop {
        let n = reader.read(&mut byte).await?;
        if n == 0 {
            break;
        }
        buf.push(byte[0]);
        if byte[0] == b'\n' || buf.len() >= max {
            break;
        }
    }
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn read_line_bounded_handles_exact_over_and_no_newline() {
        // Exact limit including newline
        let mut r = BufReader::new(&b"abcde\n"[..]);
        assert_eq!(
            read_line_bounded(&mut r, 6).await.unwrap(),
            LineRead::Line("abcde\n".to_string())
        );
        assert_eq!(read_line_bounded(&mut r, 6).await.unwrap(), LineRead::Eof);

        // Over limit with newline
        let mut r = BufReader::new(&b"abcdef\n"[..]);
        assert_eq!(read_line_bounded(&mut r, 6).await.unwrap(), LineRead::TooLong);

        // Over limit without newline (never allocates unbounded memory)
        let huge = vec![b'x'; 256];
        let mut r = BufReader::new(&huge[..]);
        assert_eq!(read_line_bounded(&mut r, 16).await.unwrap(), LineRead::TooLong);

        // Line without trailing newline within limit
        let mut r = BufReader::new(&b"hello"[..]);
        assert_eq!(
            read_line_bounded(&mut r, 16).await.unwrap(),
            LineRead::Line("hello".to_string())
        );
    }
}
