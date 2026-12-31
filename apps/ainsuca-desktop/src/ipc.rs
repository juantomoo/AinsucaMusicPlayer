use std::fs;
use std::io::{BufRead, BufReader, Write};
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
#[cfg(unix)]
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};

/// Comando externo recibido vía MPRIS2 (D-Bus) o socket IPC local (`ainsuca` CLI / agentes IA).
pub enum ExternalCmd {
    Play,
    Pause,
    PlayPause,
    Stop,
    Next,
    Prev,
    SeekRelativeUs(i64),
    SetPositionMs(u64),
    SetVolume(f32),
    SetShuffle(bool),
    SetLoopStatus(String),
    Raise,
    Quit,
    OpenUri(String),
    /// Petición síncrona JSON-lines desde CLI / scripts externos / agentes IA.
    IpcRequest {
        cmd: String,
        args: Value,
        reply: mpsc::SyncSender<Result<Value, String>>,
    },
}

#[cfg(unix)]
pub fn default_socket_path() -> PathBuf {
    if let Ok(dir) = std::env::var("XDG_RUNTIME_DIR")
        && !dir.is_empty()
    {
        return PathBuf::from(dir).join("ainsuca.sock");
    }
    let uid = unsafe_uid_fallback();
    std::env::temp_dir().join(format!("ainsuca-{uid}.sock"))
}

#[cfg(unix)]
fn unsafe_uid_fallback() -> String {
    std::env::var("UID")
        .or_else(|_| std::env::var("USER"))
        .unwrap_or_else(|_| std::process::id().to_string())
}

#[allow(dead_code)]
pub struct IpcServer {
    #[cfg(unix)]
    socket_path: PathBuf,
}

impl Drop for IpcServer {
    fn drop(&mut self) {
        #[cfg(unix)]
        let _ = fs::remove_file(&self.socket_path);
    }
}

/// Inicia el servidor Unix socket JSON-lines (`$XDG_RUNTIME_DIR/ainsuca.sock`, modo `0600`).
#[cfg(unix)]
pub fn spawn_ipc_server(tx: mpsc::Sender<ExternalCmd>) -> Option<IpcServer> {
    let socket_path = default_socket_path();
    if let Some(parent) = socket_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    // Limpia socket huérfano solo si nadie responde.
    if socket_path.exists() {
        if UnixStream::connect(&socket_path).is_ok() {
            // Ya hay otra instancia escuchando; no pisar su socket.
            return None;
        }
        let _ = fs::remove_file(&socket_path);
    }

    let listener = UnixListener::bind(&socket_path).ok()?;
    if let Ok(meta) = fs::metadata(&socket_path) {
        let mut perms = meta.permissions();
        perms.set_mode(0o600);
        let _ = fs::set_permissions(&socket_path, perms);
    }

    let path_for_thread = socket_path.clone();
    let _ = thread::Builder::new()
        .name("ainsuca-ipc".into())
        .spawn(move || {
            for conn in listener.incoming() {
                let Ok(stream) = conn else { continue };
                let tx_conn = tx.clone();
                let _ = thread::Builder::new()
                    .name("ainsuca-ipc-client".into())
                    .spawn(move || handle_client(stream, tx_conn));
            }
            let _ = path_for_thread;
        });

    Some(IpcServer { socket_path })
}

#[cfg(unix)]
fn handle_client(stream: UnixStream, tx: mpsc::Sender<ExternalCmd>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(12)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(12)));
    let Ok(write_stream) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(stream);
    let mut writer = write_stream;
    let mut line = String::new();

    while reader.read_line(&mut line).is_ok_and(|n| n > 0) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            line.clear();
            continue;
        }
        if trimmed.len() > 256 * 1024 {
            let _ = writeln!(writer, "{}", json!({"ok": false, "error": "solicitud demasiado grande"}));
            break;
        }
        let resp = match serde_json::from_str::<Value>(trimmed) {
            Ok(v) => {
                let cmd = v
                    .get("cmd")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim()
                    .to_string();
                let args = v.get("args").cloned().unwrap_or_else(|| json!({}));
                if cmd.is_empty() {
                    json!({"ok": false, "error": "falta campo 'cmd'"})
                } else if cmd == "ping" {
                    json!({"ok": true, "data": {"pong": true}})
                } else {
                    let (rtx, rrx) = mpsc::sync_channel(1);
                    if tx
                        .send(ExternalCmd::IpcRequest {
                            cmd,
                            args,
                            reply: rtx,
                        })
                        .is_err()
                    {
                        json!({"ok": false, "error": "aplicación cerrada"})
                    } else {
                        match rrx.recv_timeout(Duration::from_secs(12)) {
                            Ok(Ok(data)) => json!({"ok": true, "data": data}),
                            Ok(Err(err)) => json!({"ok": false, "error": err}),
                            Err(_) => json!({"ok": false, "error": "tiempo de espera agotado"}),
                        }
                    }
                }
            }
            Err(e) => json!({"ok": false, "error": format!("JSON inválido: {e}")}),
        };
        let _ = writeln!(writer, "{resp}");
        let _ = writer.flush();
        line.clear();
    }
}

#[cfg(not(unix))]
pub fn spawn_ipc_server(_tx: mpsc::Sender<ExternalCmd>) -> Option<IpcServer> {
    None
}

pub fn file_url_from_path(path: &Path) -> String {
    let raw = path.to_string_lossy();
    let mut out = String::with_capacity(raw.len() + 16);
    out.push_str("file://");
    for b in raw.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => {
                out.push(b as char);
            }
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}
