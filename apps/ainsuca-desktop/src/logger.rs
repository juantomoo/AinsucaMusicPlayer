use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_LOG_BYTES: u64 = 2 * 1024 * 1024;

pub fn log_file_path() -> PathBuf {
    #[cfg(windows)]
    {
        if let Ok(local) = std::env::var("LOCALAPPDATA")
            && !local.is_empty()
        {
            return PathBuf::from(local).join("Ainsuca").join("ainsuca.log");
        }
    }
    if let Ok(xdg) = std::env::var("XDG_STATE_HOME")
        && !xdg.is_empty()
    {
        return PathBuf::from(xdg).join("ainsuca").join("ainsuca.log");
    }
    if let Ok(home) = std::env::var("HOME")
        && !home.is_empty()
    {
        return PathBuf::from(home)
            .join(".local")
            .join("state")
            .join("ainsuca")
            .join("ainsuca.log");
    }
    std::env::temp_dir().join("ainsuca.log")
}

fn log_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

fn stderr_debug_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        std::env::var("AINSUCA_DEBUG").is_ok_and(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            || std::env::args().any(|a| a == "--debug")
    })
}

pub fn append_log(level: &str, category: &str, message: &str) {
    let ts_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let secs = ts_ms / 1000;
    let ms = ts_ms % 1000;
    let clean = message.replace(['\r', '\n'], " ");
    let line = format!("[{secs}.{ms:03}] [{level}] [{category}] {clean}\n");

    if stderr_debug_enabled() || level == "ERROR" {
        eprint!("{line}");
    }

    let _guard = log_lock().lock().unwrap_or_else(|e| e.into_inner());
    let path = log_file_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(meta) = fs::metadata(&path)
        && meta.len() >= MAX_LOG_BYTES
    {
        let backup = path.with_extension("log.1");
        let _ = fs::rename(&path, backup);
    }
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&path) {
        let _ = f.write_all(line.as_bytes());
    }
}

pub fn read_log_tail(max_lines: usize) -> String {
    let path = log_file_path();
    let Ok(raw) = fs::read_to_string(&path) else {
        return String::new();
    };
    let lines: Vec<&str> = raw.lines().collect();
    let start = lines.len().saturating_sub(max_lines);
    lines[start..].join("\n")
}

pub fn clear_log_file() {
    let _guard = log_lock().lock().unwrap_or_else(|e| e.into_inner());
    let path = log_file_path();
    let _ = fs::write(&path, "");
}

pub fn build_github_issue_url(summary: &str, body: &str) -> String {
    let enc = |s: &str| {
        let mut out = String::with_capacity(s.len());
        for b in s.bytes() {
            match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                    out.push(b as char)
                }
                b' ' => out.push('+'),
                _ => out.push_str(&format!("%{b:02X}")),
            }
        }
        out
    };
    let title = enc(&format!("[Debug] {summary}"));
    let body_trim: String = body.chars().take(1500).collect();
    format!(
        "https://github.com/juantomoo/AinsucaMusicPlayer/issues/new?title={title}&body={}",
        enc(&body_trim)
    )
}
