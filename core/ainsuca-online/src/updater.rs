use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::http::{OnlineError, Result, download_file_with_progress, get_json, is_http_url};

pub const DEFAULT_GITHUB_REPO: &str = "juantomoo/AinsucaMusicPlayer";
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub tag: String,
    pub release_url: String,
    pub notes: String,
    pub update_available: bool,
    pub linux_asset_url: Option<String>,
    pub linux_sha256_url: Option<String>,
    pub android_asset_url: Option<String>,
    #[serde(default)]
    pub windows_asset_url: Option<String>,
    #[serde(default)]
    pub windows_win7_asset_url: Option<String>,
    #[serde(default)]
    pub xbox_asset_url: Option<String>,
}

fn parse_semver(raw: &str) -> Option<(u64, u64, u64, Option<String>)> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let (core, pre) = match trimmed.split_once('-') {
        Some((c, p)) => (c, Some(p.split('+').next().unwrap_or(p).to_string())),
        None => (trimmed.split('+').next().unwrap_or(trimmed), None),
    };
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    Some((major, minor, patch, pre))
}

fn cmp_prerelease(a: Option<&str>, b: Option<&str>) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    match (a, b) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(pa), Some(pb)) => {
            let mut ia = pa.split('.');
            let mut ib = pb.split('.');
            loop {
                match (ia.next(), ib.next()) {
                    (None, None) => return Ordering::Equal,
                    (None, Some(_)) => return Ordering::Less,
                    (Some(_), None) => return Ordering::Greater,
                    (Some(xa), Some(xb)) => {
                        let ord = match (xa.parse::<u64>(), xb.parse::<u64>()) {
                            (Ok(na), Ok(nb)) => na.cmp(&nb),
                            _ => xa.cmp(xb),
                        };
                        if ord != Ordering::Equal {
                            return ord;
                        }
                    }
                }
            }
        }
    }
}

pub fn is_newer_version(latest: &str, current: &str) -> bool {
    let (Some(la), Some(cu)) = (parse_semver(latest), parse_semver(current)) else {
        return false;
    };
    match (la.0, la.1, la.2).cmp(&(cu.0, cu.1, cu.2)) {
        std::cmp::Ordering::Greater => true,
        std::cmp::Ordering::Less => false,
        std::cmp::Ordering::Equal => {
            cmp_prerelease(la.3.as_deref(), cu.3.as_deref()) == std::cmp::Ordering::Greater
        }
    }
}

fn is_allowed_release_url(url: &str) -> bool {
    if !is_http_url(url) || !url.starts_with("https://") {
        return false;
    }
    let rest = &url["https://".len()..];
    let host = rest.split(['/', '?', '#']).next().unwrap_or("").to_ascii_lowercase();
    host == "github.com"
        || host == "api.github.com"
        || host.ends_with(".githubusercontent.com")
}

/// Consulta GitHub Releases para comprobar si existe una versión más reciente.
/// No falla si no hay release publicada aún (devuelve `update_available: false`).
pub fn check_latest_release(repo: &str, current_version: &str) -> Result<UpdateInfo> {
    let clean_repo = repo.trim().trim_matches('/');
    let url = format!("https://api.github.com/repos/{clean_repo}/releases/latest");
    let v: Value = match get_json(&url) {
        Ok(val) => val,
        Err(OnlineError::Http(msg)) if msg.contains("404") => {
            return Ok(UpdateInfo {
                current_version: current_version.to_string(),
                latest_version: current_version.to_string(),
                tag: format!("v{current_version}"),
                release_url: format!("https://github.com/{clean_repo}/releases"),
                notes: "Aún no hay releases publicados.".into(),
                update_available: false,
                linux_asset_url: None,
                linux_sha256_url: None,
                android_asset_url: None,
                windows_asset_url: None,
                windows_win7_asset_url: None,
                xbox_asset_url: None,
            });
        }
        Err(e) => return Err(e),
    };

    let tag = v
        .get("tag_name")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    let latest_version = tag.trim_start_matches(['v', 'V']).to_string();
    let release_url = v
        .get("html_url")
        .and_then(|x| x.as_str())
        .filter(|u| is_http_url(u))
        .unwrap_or("")
        .to_string();
    let notes = v
        .get("body")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .chars()
        .take(600)
        .collect::<String>();

    let mut linux_asset_url = None;
    let mut linux_sha256_url = None;
    let mut android_asset_url = None;
    let mut windows_asset_url = None;
    let mut windows_win7_asset_url = None;
    let mut xbox_asset_url = None;
    if let Some(assets) = v.get("assets").and_then(|x| x.as_array()) {
        for a in assets {
            let name = a.get("name").and_then(|x| x.as_str()).unwrap_or("");
            let dl = a.get("browser_download_url").and_then(|x| x.as_str()).unwrap_or("");
            if !is_allowed_release_url(dl) {
                continue;
            }
            if name.ends_with("-linux-x86_64.tar.gz") {
                linux_asset_url = Some(dl.to_string());
            } else if name.ends_with("-linux-x86_64.tar.gz.sha256") {
                linux_sha256_url = Some(dl.to_string());
            } else if name.ends_with(".apk") {
                android_asset_url = Some(dl.to_string());
            } else if name.ends_with("-win7-x86_64.zip") {
                windows_win7_asset_url = Some(dl.to_string());
            } else if name.ends_with("-windows-x86_64.zip") {
                windows_asset_url = Some(dl.to_string());
            } else if name.ends_with(".msix") || name.ends_with(".appx") {
                xbox_asset_url = Some(dl.to_string());
            }
        }
    }

    let update_available = is_newer_version(&latest_version, current_version);
    Ok(UpdateInfo {
        current_version: current_version.to_string(),
        latest_version,
        tag,
        release_url,
        notes,
        update_available,
        linux_asset_url,
        linux_sha256_url,
        android_asset_url,
        windows_asset_url,
        windows_win7_asset_url,
        xbox_asset_url,
    })
}

fn verify_sha256_if_available(archive_path: &Path, sha_url: Option<&str>) -> Result<()> {
    let Some(u) = sha_url else {
        return Ok(());
    };
    if !is_allowed_release_url(u) {
        return Err(OnlineError::Http("URL de checksum no permitida".into()));
    }
    let bytes = crate::http::download_bytes(u, 4096)?;
    let text = String::from_utf8_lossy(&bytes);
    let expected = text
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    if expected.len() != 64 || !expected.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(OnlineError::Http("archivo .sha256 inválido".into()));
    }
    let out = Command::new("sha256sum")
        .arg(archive_path)
        .output()
        .map_err(|e| OnlineError::Http(format!("no se pudo ejecutar sha256sum: {e}")))?;
    if !out.status.success() {
        return Err(OnlineError::Http("sha256sum falló".into()));
    }
    let actual = String::from_utf8_lossy(&out.stdout)
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    if actual != expected {
        return Err(OnlineError::Http("el checksum SHA-256 no coincide".into()));
    }
    Ok(())
}

/// Descarga, verifica SHA-256 y reemplaza atómicamente `~/.local/bin/{ainsuca,ainsuca-desktop}`
/// conservando copia `.bak` por seguridad.
pub fn apply_linux_update(info: &UpdateInfo, install_dir: &Path) -> Result<PathBuf> {
    let Some(ref url) = info.linux_asset_url else {
        return Err(OnlineError::Http(
            "este release no contiene paquete Linux x86_64".into(),
        ));
    };
    if !is_allowed_release_url(url) {
        return Err(OnlineError::Http("URL de actualización no permitida".into()));
    }
    let tmp_root = std::env::temp_dir().join(format!("ainsuca-update-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp_root);
    fs::create_dir_all(&tmp_root).map_err(|e| OnlineError::Http(e.to_string()))?;

    let cancel = AtomicBool::new(false);
    let (tar_path, _) = download_file_with_progress(
        url,
        &tmp_root,
        "ainsuca-release",
        None,
        None,
        180 * 1024 * 1024,
        &cancel,
        |_, _| {},
    )?;

    if let Err(e) = verify_sha256_if_available(&tar_path, info.linux_sha256_url.as_deref()) {
        let _ = fs::remove_dir_all(&tmp_root);
        return Err(e);
    }

    let extract_dir = tmp_root.join("extracted");
    fs::create_dir_all(&extract_dir).map_err(|e| OnlineError::Http(e.to_string()))?;
    let status = Command::new("tar")
        .args(["-xzf"])
        .arg(&tar_path)
        .arg("-C")
        .arg(&extract_dir)
        .status()
        .map_err(|e| OnlineError::Http(format!("no se pudo ejecutar tar: {e}")))?;
    if !status.success() {
        let _ = fs::remove_dir_all(&tmp_root);
        return Err(OnlineError::Http("no se pudo extraer el paquete .tar.gz".into()));
    }

    fs::create_dir_all(install_dir).map_err(|e| OnlineError::Http(e.to_string()))?;
    let mut pkg_root = extract_dir.clone();
    if let Ok(entries) = fs::read_dir(&extract_dir) {
        for e in entries.flatten() {
            if e.path().is_dir() && e.path().join("ainsuca").is_file() {
                pkg_root = e.path();
                break;
            }
        }
    }

    for bin in ["ainsuca", "ainsuca-desktop"] {
        let src = pkg_root.join(bin);
        if !src.is_file() {
            continue;
        }
        let dst = install_dir.join(bin);
        let bak = install_dir.join(format!("{bin}.bak"));
        let staging = install_dir.join(format!(".{bin}.new"));
        fs::copy(&src, &staging).map_err(|e| OnlineError::Http(e.to_string()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&staging, fs::Permissions::from_mode(0o755));
        }
        if dst.is_file() {
            let _ = fs::rename(&dst, &bak);
        }
        if let Err(e) = fs::rename(&staging, &dst) {
            if bak.is_file() {
                let _ = fs::rename(&bak, &dst);
            }
            let _ = fs::remove_dir_all(&tmp_root);
            return Err(OnlineError::Http(e.to_string()));
        }
    }

    let _ = fs::remove_dir_all(&tmp_root);
    Ok(install_dir.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_semver_and_prereleases() {
        assert!(is_newer_version("0.1.0-alpha.1", "0.1.0-alpha.0"));
        assert!(is_newer_version("0.1.0", "0.1.0-alpha.9"));
        assert!(is_newer_version("v0.2.0", "0.1.9"));
        assert!(!is_newer_version("0.1.0-alpha.0", "0.1.0-alpha.0"));
        assert!(!is_newer_version("0.1.0-alpha.0", "0.1.0"));
    }

    #[test]
    fn restricts_release_hosts_to_github() {
        assert!(is_allowed_release_url(
            "https://github.com/juantomoo/AinsucaMusicPlayer/releases/download/v0.2.0/a.tar.gz"
        ));
        assert!(is_allowed_release_url(
            "https://objects.githubusercontent.com/github-production-release-asset/1"
        ));
        assert!(!is_allowed_release_url("https://evil.example/a.tar.gz"));
        assert!(!is_allowed_release_url("http://github.com/a.tar.gz"));
    }
}
