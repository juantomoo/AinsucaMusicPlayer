use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use thiserror::Error;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

pub const USER_AGENT: &str = "Ainsuca/0.1 (OpenSource Music Player; Linux)";
const MAX_JSON_BYTES: usize = 8 * 1024 * 1024;
const MAX_TEXT_BYTES: usize = 4 * 1024 * 1024;
static PART_COUNTER: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Error)]
pub enum OnlineError {
    #[error("error de red: {0}")]
    Http(String),

    #[error("error leyendo respuesta JSON: {0}")]
    Json(String),

    #[error("no se encontraron resultados")]
    Empty,
}

pub type Result<T> = std::result::Result<T, OnlineError>;

/// Configura `ureq 3.6` con `TlsProvider::NativeTls` + `RootCerts::PlatformVerifier`
/// y reutiliza un solo pool HTTP/TLS global para consultas ligeras.
fn shared_agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        let tls = TlsConfig::builder()
            .provider(TlsProvider::NativeTls)
            .root_certs(RootCerts::PlatformVerifier)
            .build();
        ureq::Agent::config_builder()
            .tls_config(tls)
            .timeout_global(Some(Duration::from_secs(12)))
            .timeout_connect(Some(Duration::from_secs(6)))
            .max_redirects(5)
            .user_agent(USER_AGENT)
            .http_status_as_error(true)
            .build()
            .into()
    })
}

fn shared_download_agent() -> &'static ureq::Agent {
    static DL_AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    DL_AGENT.get_or_init(|| {
        let tls = TlsConfig::builder()
            .provider(TlsProvider::NativeTls)
            .root_certs(RootCerts::PlatformVerifier)
            .build();
        ureq::Agent::config_builder()
            .tls_config(tls)
            .timeout_global(Some(Duration::from_secs(180)))
            .timeout_connect(Some(Duration::from_secs(10)))
            .max_redirects(5)
            .user_agent(USER_AGENT)
            .http_status_as_error(true)
            .build()
            .into()
    })
}

/// Comprueba que una URL use estrictamente `http://` o `https://` y no contenga caracteres de control.
pub fn is_http_url(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.bytes().any(|b| b <= b' ' || b == 0x7f) {
        return false;
    }
    let Some(rest) = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
    else {
        return false;
    };
    let host_port = rest.split(['/', '?', '#']).next().unwrap_or("");
    !host_port.is_empty() && !host_port.starts_with('@')
}

/// Limpia valores de cabeceras HTTP para impedir inyección CRLF.
pub fn sanitize_header_value(raw: &str) -> Option<String> {
    let cleaned: String = raw
        .chars()
        .filter(|&c| c != '\r' && c != '\n' && c != '\0')
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

pub fn get_json<T: serde::de::DeserializeOwned>(url: &str) -> Result<T> {
    if !is_http_url(url) {
        return Err(OnlineError::Http("URL inválida o esquema no permitido".into()));
    }
    let resp = shared_agent()
        .get(url)
        .header("Accept", "application/json")
        .call()
        .map_err(|e| OnlineError::Http(e.to_string()))?;
    let mut buf = Vec::new();
    resp.into_body()
        .into_reader()
        .take((MAX_JSON_BYTES + 1) as u64)
        .read_to_end(&mut buf)
        .map_err(|e| OnlineError::Http(e.to_string()))?;
    if buf.len() > MAX_JSON_BYTES {
        return Err(OnlineError::Json("respuesta JSON excede límite seguro (8 MiB)".into()));
    }
    serde_json::from_slice(&buf).map_err(|e| OnlineError::Json(e.to_string()))
}

pub fn get_json_with_user_agent<T: serde::de::DeserializeOwned>(
    url: &str,
    user_agent: &str,
) -> Result<T> {
    if !is_http_url(url) {
        return Err(OnlineError::Http("URL inválida o esquema no permitido".into()));
    }
    let ua = sanitize_header_value(user_agent).unwrap_or_else(|| USER_AGENT.to_string());
    let resp = shared_agent()
        .get(url)
        .header("Accept", "application/json")
        .header("User-Agent", &ua)
        .call()
        .map_err(|e| OnlineError::Http(e.to_string()))?;
    let mut buf = Vec::new();
    resp.into_body()
        .into_reader()
        .take((MAX_JSON_BYTES + 1) as u64)
        .read_to_end(&mut buf)
        .map_err(|e| OnlineError::Http(e.to_string()))?;
    if buf.len() > MAX_JSON_BYTES {
        return Err(OnlineError::Json("respuesta JSON excede límite seguro (8 MiB)".into()));
    }
    serde_json::from_slice(&buf).map_err(|e| OnlineError::Json(e.to_string()))
}

pub fn post_json_body<T: serde::de::DeserializeOwned>(
    url: &str,
    body_json: &str,
    referer: Option<&str>,
    user_agent: Option<&str>,
) -> Result<T> {
    if !is_http_url(url) {
        return Err(OnlineError::Http("URL inválida o esquema no permitido".into()));
    }
    let mut req = shared_agent()
        .post(url)
        .header("Accept", "application/json")
        .header("Content-Type", "application/json");
    if let Some(r) = referer.and_then(sanitize_header_value) {
        req = req.header("Referer", &r);
    }
    if let Some(ua) = user_agent.and_then(sanitize_header_value) {
        req = req.header("User-Agent", &ua);
    }
    let resp = req
        .send(body_json)
        .map_err(|e| OnlineError::Http(e.to_string()))?;
    let mut buf = Vec::new();
    resp.into_body()
        .into_reader()
        .take((MAX_JSON_BYTES + 1) as u64)
        .read_to_end(&mut buf)
        .map_err(|e| OnlineError::Http(e.to_string()))?;
    if buf.len() > MAX_JSON_BYTES {
        return Err(OnlineError::Json("respuesta JSON excede límite seguro (8 MiB)".into()));
    }
    serde_json::from_slice(&buf).map_err(|e| OnlineError::Json(e.to_string()))
}

pub fn get_text_with_referer(url: &str, referer: Option<&str>) -> Result<String> {
    if !is_http_url(url) {
        return Err(OnlineError::Http("URL inválida o esquema no permitido".into()));
    }
    let mut req = shared_agent()
        .get(url)
        .header(
            "Accept",
            "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
        )
        .header("Accept-Language", "en-US,en;q=0.9");
    if let Some(r) = referer.and_then(sanitize_header_value) {
        req = req.header("Referer", &r);
    }
    let resp = req.call().map_err(|e| OnlineError::Http(e.to_string()))?;
    let mut buf = Vec::new();
    resp.into_body()
        .into_reader()
        .take((MAX_TEXT_BYTES + 1) as u64)
        .read_to_end(&mut buf)
        .map_err(|e| OnlineError::Http(e.to_string()))?;
    if buf.len() > MAX_TEXT_BYTES {
        return Err(OnlineError::Http("respuesta HTML excede límite seguro (4 MiB)".into()));
    }
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

pub fn download_bytes(url: &str, max_bytes: usize) -> Result<Vec<u8>> {
    if !is_http_url(url) {
        return Err(OnlineError::Http("URL inválida o esquema no permitido".into()));
    }
    let resp = shared_agent()
        .get(url)
        .call()
        .map_err(|e| OnlineError::Http(e.to_string()))?;
    let mut buf = Vec::new();
    resp.into_body()
        .into_reader()
        .take(max_bytes as u64)
        .read_to_end(&mut buf)
        .map_err(|e| OnlineError::Http(e.to_string()))?;
    Ok(buf)
}

fn infer_audio_ext(content_type: Option<&str>, url: &str) -> &'static str {
    if let Some(ct) = content_type {
        let lower = ct.to_ascii_lowercase();
        if lower.contains("flac") {
            return "flac";
        }
        if lower.contains("ogg") || lower.contains("vorbis") {
            return "ogg";
        }
        if lower.contains("opus") {
            return "opus";
        }
        if lower.contains("mp4") || lower.contains("aac") || lower.contains("m4a") {
            return "m4a";
        }
        if lower.contains("wav") || lower.contains("wave") {
            return "wav";
        }
        if lower.contains("mpeg") || lower.contains("mp3") {
            return "mp3";
        }
    }
    let path_part = url.split(['?', '#']).next().unwrap_or(url).to_ascii_lowercase();
    for ext in ["flac", "ogg", "opus", "m4a", "aac", "wav", "mp3"] {
        if path_part.ends_with(&format!(".{ext}")) {
            return ext;
        }
    }
    "mp3"
}

fn unique_dest_path(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let candidate = dir.join(format!("{stem}.{ext}"));
    if !candidate.exists() {
        return candidate;
    }
    for n in 2..=9999 {
        let alt = dir.join(format!("{stem} ({n}).{ext}"));
        if !alt.exists() {
            return alt;
        }
    }
    let id = PART_COUNTER.fetch_add(1, Ordering::Relaxed);
    dir.join(format!("{stem}-{id}.{ext}"))
}

/// Descarga un archivo de audio reportando progreso (`bytes_descargados`, `content_length_opcional`)
/// y respetando una bandera de cancelación (`cancel`) en cada bloque leído.
/// Usa un `.part` único y renombrado atómico sin sobrescribir archivos existentes.
#[allow(clippy::too_many_arguments)]
pub fn download_file_with_progress(
    url: &str,
    dest_dir: &Path,
    file_stem: &str,
    referer: Option<&str>,
    user_agent: Option<&str>,
    max_bytes: u64,
    cancel: &AtomicBool,
    mut on_progress: impl FnMut(u64, Option<u64>),
) -> Result<(PathBuf, u64)> {
    if cancel.load(Ordering::Relaxed) {
        return Err(OnlineError::Http("descarga cancelada".into()));
    }
    if !is_http_url(url) {
        return Err(OnlineError::Http("URL inválida o esquema no permitido".into()));
    }
    fs::create_dir_all(dest_dir).map_err(|e| OnlineError::Http(e.to_string()))?;

    let mut req = shared_download_agent().get(url);
    if let Some(r) = referer.and_then(sanitize_header_value) {
        req = req.header("Referer", &r);
    }
    if let Some(ua) = user_agent.and_then(sanitize_header_value) {
        req = req.header("User-Agent", &ua);
    }
    let resp = req.call().map_err(|e| OnlineError::Http(e.to_string()))?;

    let total_bytes = resp
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.trim().parse::<u64>().ok())
        .filter(|&n| n > 0 && n <= max_bytes);

    let ct = resp
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .map(ToString::to_string);
    if let Some(ref c) = ct {
        let lower = c.to_ascii_lowercase();
        if lower.contains("text/html")
            || lower.contains("text/plain")
            || lower.contains("application/json")
            || lower.contains("application/xml")
        {
            return Err(OnlineError::Http(format!(
                "el servidor devolvió contenido no-audio ({c})"
            )));
        }
    }

    let ext = infer_audio_ext(ct.as_deref(), url);
    let seq = PART_COUNTER.fetch_add(1, Ordering::Relaxed);
    let part_path = dest_dir.join(format!(".ainsuca-{}-{seq}.{ext}.part", std::process::id()));

    let mut file = fs::File::create(&part_path).map_err(|e| OnlineError::Http(e.to_string()))?;
    let mut reader = resp.into_body().into_reader().take(max_bytes + 1);
    let mut buf = [0u8; 32 * 1024];
    let mut written: u64 = 0;
    let mut last_reported: u64 = 0;
    on_progress(0, total_bytes);

    loop {
        if cancel.load(Ordering::Relaxed) {
            drop(file);
            let _ = fs::remove_file(&part_path);
            return Err(OnlineError::Http("descarga cancelada".into()));
        }
        let n = match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) => {
                drop(file);
                let _ = fs::remove_file(&part_path);
                return Err(OnlineError::Http(e.to_string()));
            }
        };
        if let Err(e) = file.write_all(&buf[..n]) {
            drop(file);
            let _ = fs::remove_file(&part_path);
            return Err(OnlineError::Http(e.to_string()));
        }
        written += n as u64;
        if written > max_bytes {
            drop(file);
            let _ = fs::remove_file(&part_path);
            return Err(OnlineError::Http(
                "el archivo excede el tamaño máximo permitido".into(),
            ));
        }
        if written - last_reported >= 64 * 1024 {
            last_reported = written;
            on_progress(written, total_bytes);
        }
    }
    drop(file);
    on_progress(written, total_bytes);

    if written < 1024 {
        let _ = fs::remove_file(&part_path);
        return Err(OnlineError::Http(
            "el archivo descargado es demasiado pequeño o inválido".into(),
        ));
    }

    let dest_path = unique_dest_path(dest_dir, file_stem, ext);
    fs::rename(&part_path, &dest_path).map_err(|e| {
        let _ = fs::remove_file(&part_path);
        OnlineError::Http(e.to_string())
    })?;
    Ok((dest_path, written))
}

/// Descarga un archivo de audio a `dest_dir/<file_stem>.<ext>` usando un `.part` único
/// y renombrado atómico sin sobrescribir archivos existentes.
/// Respeta `Referer`/`User-Agent`, rechaza respuestas HTML/JSON/XML y detecta extensión real.
pub fn download_file_with_headers(
    url: &str,
    dest_dir: &Path,
    file_stem: &str,
    referer: Option<&str>,
    user_agent: Option<&str>,
    max_bytes: u64,
) -> Result<(PathBuf, u64)> {
    let never_cancel = AtomicBool::new(false);
    download_file_with_progress(
        url,
        dest_dir,
        file_stem,
        referer,
        user_agent,
        max_bytes,
        &never_cancel,
        |_, _| {},
    )
}

/// Codificación RFC-3986 mínima para query params.
pub fn url_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 3);
    for b in input.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b' ' => out.push_str("%20"),
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

/// Decodifica entidades HTML nombradas y numéricas (`&#8217;`, `&#x27;`).
pub fn decode_html_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let basic = s
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ");

    let mut out = String::with_capacity(basic.len());
    let mut rest = basic.as_str();
    while let Some(idx) = rest.find("&#") {
        out.push_str(&rest[..idx]);
        let after = &rest[idx + 2..];
        if let Some(semi) = after.find(';')
            && semi > 0
            && semi <= 8
        {
            let num = &after[..semi];
            let parsed = if let Some(hex) = num.strip_prefix('x').or_else(|| num.strip_prefix('X')) {
                u32::from_str_radix(hex, 16).ok()
            } else {
                num.parse::<u32>().ok()
            };
            if let Some(ch) = parsed.and_then(char::from_u32) {
                out.push(ch);
                rest = &after[semi + 1..];
                continue;
            }
        }
        out.push_str("&#");
        rest = after;
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_http_urls_and_entities() {
        assert!(is_http_url("https://example.com/a.mp3"));
        assert!(!is_http_url("file:///etc/passwd"));
        assert!(!is_http_url("https://example.com\r\nEvil: 1"));
        assert_eq!(sanitize_header_value("https://a.com/\r\nX:1"), Some("https://a.com/X:1".into()));
        assert_eq!(
            decode_html_entities("Don&#39;t &amp; won&#x27;t &#8212; ok"),
            "Don't & won't — ok"
        );
    }

    #[test]
    fn download_respects_pre_cancelled_flag() {
        let cancel = AtomicBool::new(true);
        let dir = std::env::temp_dir().join("ainsuca-cancel-test");
        let res = download_file_with_progress(
            "https://example.com/a.mp3",
            &dir,
            "a",
            None,
            None,
            1024 * 1024,
            &cancel,
            |_, _| {},
        );
        assert!(res.is_err());
        assert!(res.unwrap_err().to_string().contains("cancelada"));
    }
}
