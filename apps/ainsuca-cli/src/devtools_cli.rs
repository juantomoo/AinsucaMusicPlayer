use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

use ainsuca_online::{CURRENT_VERSION, DEFAULT_GITHUB_REPO, check_latest_release};
use anyhow::{Context, Result};
use clap::Subcommand;
use serde_json::{Value, json};

use crate::agent_cli::{ipc_call, print_val};

#[derive(Subcommand)]
pub enum UiCmd {
    /// Devuelve un snapshot estructurado completo del estado visual y de depuración de `ainsuca-desktop`.
    Snapshot,
    /// Captura la ventana real de `ainsuca-desktop` en formato PNG (vía Iced, funciona en Wayland y X11).
    Screenshot {
        /// Ruta PNG de salida.
        #[arg(default_value = "/tmp/ainsuca-screenshot.png")]
        path: PathBuf,
    },
    /// Redimensiona la ventana de `ainsuca-desktop` (útil para probar layouts móvil/escritorio).
    Resize { width: f32, height: f32 },
    /// Cambia idioma, tema, acento, estilo de superficie, esquinas, escala tipográfica o halos en vivo.
    Theme {
        #[arg(long)]
        lang: Option<String>,
        #[arg(long)]
        theme: Option<String>,
        #[arg(long)]
        accent: Option<String>,
        #[arg(long)]
        card_style: Option<String>,
        #[arg(long)]
        corner_radius: Option<String>,
        #[arg(long)]
        font_scale: Option<f32>,
        #[arg(long)]
        backdrop_enabled: Option<bool>,
        #[arg(long)]
        backdrop_darkness: Option<f32>,
        #[arg(long)]
        halo_intensity: Option<f32>,
    },
    /// Dispara una acción de la interfaz de `ainsuca-desktop` (ej. check_update, open_explore, stream_search, radio_category, queue_tab, stage_mode).
    Action {
        action: String,
        /// Argumentos JSON opcionales para la acción (ej. '{"query":"Depeche Mode"}').
        #[arg(default_value = "{}")]
        args: String,
    },
    /// Lee el registro circular de eventos, toasts y errores de depuración de `ainsuca-desktop`.
    Logs {
        #[arg(long)]
        clear: bool,
    },
}

pub fn handle_ui(socket: &Path, sub: UiCmd, as_json: bool) -> Result<()> {
    match sub {
        UiCmd::Snapshot => {
            print_val(&ipc_call(socket, "ui_snapshot", json!({}))?, as_json)?;
        }
        UiCmd::Screenshot { path } => {
            let abs = if path.is_absolute() {
                path
            } else {
                std::env::current_dir()?.join(path)
            };
            print_val(
                &ipc_call(socket, "screenshot", json!({ "path": abs.to_string_lossy() }))?,
                as_json,
            )?;
        }
        UiCmd::Resize { width, height } => {
            print_val(
                &ipc_call(socket, "resize", json!({ "width": width, "height": height }))?,
                as_json,
            )?;
        }
        UiCmd::Theme {
            lang,
            theme,
            accent,
            card_style,
            corner_radius,
            font_scale,
            backdrop_enabled,
            backdrop_darkness,
            halo_intensity,
        } => {
            let mut obj = serde_json::Map::new();
            if let Some(v) = lang { obj.insert("lang".into(), json!(v)); }
            if let Some(v) = theme { obj.insert("theme".into(), json!(v)); }
            if let Some(v) = accent { obj.insert("accent".into(), json!(v)); }
            if let Some(v) = card_style { obj.insert("card_style".into(), json!(v)); }
            if let Some(v) = corner_radius { obj.insert("corner_radius".into(), json!(v)); }
            if let Some(v) = font_scale { obj.insert("font_scale".into(), json!(v)); }
            if let Some(v) = backdrop_enabled { obj.insert("backdrop_enabled".into(), json!(v)); }
            if let Some(v) = backdrop_darkness { obj.insert("backdrop_darkness".into(), json!(v)); }
            if let Some(v) = halo_intensity { obj.insert("halo_intensity".into(), json!(v)); }
            print_val(&ipc_call(socket, "set_theme", Value::Object(obj))?, as_json)?;
        }
        UiCmd::Action { action, args } => {
            let mut parsed: Value = serde_json::from_str(&args).context("args JSON inválido")?;
            if let Some(map) = parsed.as_object_mut() {
                map.insert("action".into(), json!(action));
            } else {
                parsed = json!({ "action": action });
            }
            print_val(&ipc_call(socket, "ui_action", parsed)?, as_json)?;
        }
        UiCmd::Logs { clear } => {
            print_val(&ipc_call(socket, "ui_logs", json!({ "clear": clear }))?, as_json)?;
        }
    }
    Ok(())
}

fn mcp_tools_list() -> Value {
    json!({
        "tools": [
            {
                "name": "ainsuca_ui_snapshot",
                "description": "Inspecciona el estado completo de la GUI de ainsuca-desktop (página, ventana, tema, biblioteca, reproducción, streaming, radio, descargas, letras y actualizador).",
                "inputSchema": { "type": "object", "properties": {} }
            },
            {
                "name": "ainsuca_ui_screenshot",
                "description": "Captura un PNG real de la ventana de ainsuca-desktop (Wayland/X11 vía Iced).",
                "inputSchema": {
                    "type": "object",
                    "properties": { "path": { "type": "string", "description": "Ruta PNG destino" } },
                    "required": ["path"]
                }
            },
            {
                "name": "ainsuca_ui_resize",
                "description": "Redimensiona la ventana de ainsuca-desktop (ej. 390x844 móvil o 1280x800 escritorio).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "width": { "type": "number" },
                        "height": { "type": "number" }
                    },
                    "required": ["width", "height"]
                }
            },
            {
                "name": "ainsuca_ui_navigate",
                "description": "Navega a una vista de Ainsuca (home, now, lyrics, albums, tracks, artists, radio, stream, queue, eq, duplicates, settings).",
                "inputSchema": {
                    "type": "object",
                    "properties": { "page": { "type": "string" } },
                    "required": ["page"]
                }
            },
            {
                "name": "ainsuca_ui_theme",
                "description": "Cambia en vivo tema (obsidian|oled|emerald|violet|slate|sepia), acento (amber|emerald|coral|violet|cyan|cream), estilo de tarjeta, radio de esquinas, escala tipográfica o halos.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "theme": { "type": "string" },
                        "accent": { "type": "string" },
                        "card_style": { "type": "string" },
                        "corner_radius": { "type": "string" },
                        "font_scale": { "type": "number" },
                        "backdrop_enabled": { "type": "boolean" },
                        "backdrop_darkness": { "type": "number" },
                        "halo_intensity": { "type": "number" }
                    }
                }
            },
            {
                "name": "ainsuca_ui_action",
                "description": "Ejecuta una acción de GUI (check_update, install_update, open_explore, open_soundcloud, open_ytmusic, open_downloads, toggle_info, toggle_skip_dislike, toggle_party_mode, refresh_taste, close_modal, stage_mode, queue_tab, stream_source, radio_category, search, stream_search, scan_folders).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "action": { "type": "string" },
                        "query": { "type": "string" },
                        "source": { "type": "string" },
                        "category": { "type": "string" },
                        "tab": { "type": "string" },
                        "mode": { "type": "string" }
                    },
                    "required": ["action"]
                }
            },
            {
                "name": "ainsuca_ui_logs",
                "description": "Devuelve los eventos, toasts y errores recientes registrados por ainsuca-desktop.",
                "inputSchema": {
                    "type": "object",
                    "properties": { "clear": { "type": "boolean" } }
                }
            },
            {
                "name": "ainsuca_playback",
                "description": "Controla reproducción en vivo (status|play|pause|toggle|stop|next|prev|volume|mute|shuffle|repeat|seek).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "cmd": { "type": "string" },
                        "args": { "type": "object" }
                    },
                    "required": ["cmd"]
                }
            },
            {
                "name": "ainsuca_update_check",
                "description": "Consulta GitHub Releases y comprueba si hay actualización disponible.",
                "inputSchema": {
                    "type": "object",
                    "properties": { "repo": { "type": "string" } }
                }
            }
        ]
    })
}

fn call_mcp_tool(socket: &Path, name: &str, args: &Value) -> Result<Value> {
    match name {
        "ainsuca_ui_snapshot" => ipc_call(socket, "ui_snapshot", json!({})),
        "ainsuca_ui_screenshot" => ipc_call(socket, "screenshot", args.clone()),
        "ainsuca_ui_resize" => ipc_call(socket, "resize", args.clone()),
        "ainsuca_ui_navigate" => ipc_call(socket, "navigate", args.clone()),
        "ainsuca_ui_theme" => ipc_call(socket, "set_theme", args.clone()),
        "ainsuca_ui_action" => ipc_call(socket, "ui_action", args.clone()),
        "ainsuca_ui_logs" => ipc_call(socket, "ui_logs", args.clone()),
        "ainsuca_playback" => {
            let cmd = args.get("cmd").and_then(Value::as_str).unwrap_or("status");
            let inner = args.get("args").cloned().unwrap_or_else(|| json!({}));
            ipc_call(socket, cmd, inner)
        }
        "ainsuca_update_check" => {
            let repo = args
                .get("repo")
                .and_then(Value::as_str)
                .unwrap_or(DEFAULT_GITHUB_REPO);
            let info = check_latest_release(repo, CURRENT_VERSION)?;
            Ok(serde_json::to_value(info)?)
        }
        other => anyhow::bail!("herramienta MCP desconocida: '{other}'"),
    }
}

/// Servidor MCP mínimo (JSON-RPC 2.0 sobre stdio) para que cualquier agente IA
/// pueda inspeccionar, capturar y controlar `ainsuca-desktop` como si fuera Chrome DevTools.
pub fn run_mcp_server(socket: &Path) -> Result<()> {
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut out = stdout.lock();

    for line in stdin.lock().lines() {
        let line = line?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(req) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        let id = req.get("id").cloned();
        let method = req.get("method").and_then(Value::as_str).unwrap_or("");
        let params = req.get("params").cloned().unwrap_or_else(|| json!({}));

        // Notificaciones JSON-RPC (sin `id`) no llevan respuesta.
        if id.is_none() {
            continue;
        }
        let id = id.unwrap_or(Value::Null);

        let response = match method {
            "initialize" => json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "protocolVersion": "2024-11-05",
                    "capabilities": { "tools": {} },
                    "serverInfo": { "name": "ainsuca-devtools", "version": CURRENT_VERSION }
                }
            }),
            "ping" => json!({ "jsonrpc": "2.0", "id": id, "result": {} }),
            "tools/list" => json!({ "jsonrpc": "2.0", "id": id, "result": mcp_tools_list() }),
            "tools/call" => {
                let name = params.get("name").and_then(Value::as_str).unwrap_or("");
                let tool_args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
                match call_mcp_tool(socket, name, &tool_args) {
                    Ok(val) => json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "content": [{ "type": "text", "text": serde_json::to_string_pretty(&val).unwrap_or_default() }],
                            "isError": false
                        }
                    }),
                    Err(e) => json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "content": [{ "type": "text", "text": e.to_string() }],
                            "isError": true
                        }
                    }),
                }
            }
            other => json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": { "code": -32601, "message": format!("método no soportado: {other}") }
            }),
        };

        writeln!(out, "{response}")?;
        out.flush()?;
    }

    Ok(())
}

pub fn handle_doctor(db_path: &Path, socket: &Path, as_json: bool) -> Result<()> {
    let ffmpeg = ainsuca_online::find_binary("ffmpeg").map(|p| p.display().to_string());
    let audio_backend = if cfg!(windows) {
        Some("WinMM waveOut (nativo Windows 7–11)".to_string())
    } else {
        ainsuca_online::find_binary("pw-cat").map(|p| p.display().to_string())
    };
    let ytdlp = ainsuca_online::find_binary("yt-dlp").map(|p| p.display().to_string());
    let db_exists = db_path.exists();
    let ipc_up = cfg!(unix) && socket.exists();
    let log_path = {
        #[cfg(windows)]
        {
            std::env::var("LOCALAPPDATA")
                .ok()
                .filter(|s| !s.is_empty())
                .map(|l| PathBuf::from(l).join("Ainsuca").join("ainsuca.log"))
                .unwrap_or_else(|| std::env::temp_dir().join("ainsuca.log"))
        }
        #[cfg(not(windows))]
        {
            if let Ok(xdg) = std::env::var("XDG_STATE_HOME")
                && !xdg.is_empty()
            {
                PathBuf::from(xdg).join("ainsuca").join("ainsuca.log")
            } else if let Ok(home) = std::env::var("HOME")
                && !home.is_empty()
            {
                PathBuf::from(home).join(".local").join("state").join("ainsuca").join("ainsuca.log")
            } else {
                std::env::temp_dir().join("ainsuca.log")
            }
        }
    };
    let tail: Vec<String> = std::fs::read_to_string(&log_path)
        .map(|raw| raw.lines().rev().take(15).map(ToString::to_string).collect::<Vec<_>>().into_iter().rev().collect())
        .unwrap_or_default();
    let snap = if ipc_up {
        ipc_call(socket, "ui_snapshot", json!({})).ok()
    } else {
        None
    };

    let report = json!({
        "version": CURRENT_VERSION,
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "dependencies": {
            "ffmpeg": ffmpeg,
            "audio_backend": audio_backend,
            "yt_dlp_optional": ytdlp,
        },
        "db_path": db_path.display().to_string(),
        "db_exists": db_exists,
        "socket_path": socket.display().to_string(),
        "desktop_ipc_active": ipc_up,
        "log_path": log_path.display().to_string(),
        "log_exists": log_path.exists(),
        "live_snapshot": snap,
        "recent_log_lines": tail,
    });
    if as_json {
        print_val(&report, true)?;
    } else {
        println!("Ainsuca Doctor v{} ({} {})", CURRENT_VERSION, std::env::consts::OS, std::env::consts::ARCH);
        println!("  ffmpeg:   {}", report["dependencies"]["ffmpeg"].as_str().unwrap_or("FALTA (requerido para radio/streaming)"));
        println!("  audio:    {}", report["dependencies"]["audio_backend"].as_str().unwrap_or("FALTA (pw-cat requerido en Linux)"));
        println!("  yt-dlp:   {}", report["dependencies"]["yt_dlp_optional"].as_str().unwrap_or("no instalado (opcional)"));
        println!("  SQLite:   {} ({})", db_path.display(), if db_exists { "OK" } else { "no creada aún" });
        println!("  IPC:      {} ({})", socket.display(), if ipc_up { "ACTIVO" } else { "escritorio cerrado / no disponible" });
        println!("  Log:      {} ({})", log_path.display(), if log_path.exists() { "OK" } else { "vacío" });
        if !tail.is_empty() {
            println!("\nÚltimas líneas de log:");
            for l in &tail {
                println!("  {l}");
            }
        }
    }
    Ok(())
}
