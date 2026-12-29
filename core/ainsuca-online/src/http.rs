use std::io::Read;
use std::time::Duration;

use thiserror::Error;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

pub const USER_AGENT: &str = "Ainsuca/0.1 (OpenSource Music Player; Linux)";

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

/// Configura `ureq 3.6` explícitamente con `TlsProvider::NativeTls` + `RootCerts::PlatformVerifier`
/// (OpenSSL y almacén de certificados del sistema / `SSL_CERT_FILE`), evitando el error
/// `provider Rustls requires feature: rustls`.
pub fn build_agent() -> ureq::Agent {
    let tls = TlsConfig::builder()
        .provider(TlsProvider::NativeTls)
        .root_certs(RootCerts::PlatformVerifier)
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .timeout_global(Some(Duration::from_secs(12)))
        .timeout_connect(Some(Duration::from_secs(6)))
        .user_agent(USER_AGENT)
        .http_status_as_error(true)
        .build()
        .into()
}

pub fn get_json<T: serde::de::DeserializeOwned>(url: &str) -> Result<T> {
    let agent = build_agent();
    let mut resp = agent
        .get(url)
        .header("Accept", "application/json")
        .call()
        .map_err(|e| OnlineError::Http(e.to_string()))?;
    resp.body_mut()
        .read_json::<T>()
        .map_err(|e| OnlineError::Json(e.to_string()))
}

pub fn get_text_with_referer(url: &str, referer: Option<&str>) -> Result<String> {
    let agent = build_agent();
    let mut req = agent
        .get(url)
        .header("Accept", "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8")
        .header("Accept-Language", "en-US,en;q=0.9");
    if let Some(r) = referer {
        req = req.header("Referer", r);
    }
    let mut resp = req.call().map_err(|e| OnlineError::Http(e.to_string()))?;
    resp.body_mut()
        .read_to_string()
        .map_err(|e| OnlineError::Http(e.to_string()))
}

pub fn download_bytes(url: &str, max_bytes: usize) -> Result<Vec<u8>> {
    let agent = build_agent();
    let resp = agent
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

/// Decodifica entidades HTML comunes presentes en metadatos de APIs y páginas de catálogo.
pub fn decode_html_entities(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#039;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
}
