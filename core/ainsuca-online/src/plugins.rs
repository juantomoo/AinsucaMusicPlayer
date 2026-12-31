use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Manifiesto ligero de plugin opcional (permite instalar/activar capacidades como `yt-dlp`
/// por separado según el dispositivo, evitando un binario monolítico pesado).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginManifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub capabilities: Vec<String>,
    pub platforms: Vec<String>,
    pub binary: Option<String>,
    pub install_hint: String,
    pub homepage: Option<String>,
    pub default_enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginStatus {
    pub manifest: PluginManifest,
    pub installed: bool,
    pub enabled: bool,
    pub compatible: bool,
    pub active: bool,
    pub binary_path: Option<String>,
    pub custom: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct PluginStateFile {
    enabled_overrides: std::collections::BTreeMap<String, bool>,
}

pub fn default_plugins_dir() -> PathBuf {
    #[cfg(windows)]
    {
        if let Ok(appdata) = std::env::var("APPDATA")
            && !appdata.is_empty()
        {
            return PathBuf::from(appdata).join("Ainsuca").join("plugins");
        }
    }
    if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME")
        && !xdg.is_empty()
    {
        return PathBuf::from(xdg).join("ainsuca").join("plugins");
    }
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home).join(".config").join("ainsuca").join("plugins");
    }
    PathBuf::from(".ainsuca-plugins")
}

pub fn current_platform() -> &'static str {
    if cfg!(target_os = "linux") {
        "linux"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "android") {
        "android"
    } else {
        "other"
    }
}

pub fn find_binary(name: &str) -> Option<PathBuf> {
    if name.contains('/') || name.contains('\\') || name.is_empty() {
        return None;
    }
    let names: Vec<String> = if cfg!(windows) && !name.to_ascii_lowercase().ends_with(".exe") {
        vec![format!("{name}.exe"), name.to_string()]
    } else {
        vec![name.to_string()]
    };
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        for n in &names {
            let cand = dir.join(n);
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            for n in &names {
                let cand = dir.join(n);
                if cand.is_file() {
                    return Some(cand);
                }
            }
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        for sub in [".local/bin", "bin"] {
            for n in &names {
                let cand = Path::new(&home).join(sub).join(n);
                if cand.is_file() {
                    return Some(cand);
                }
            }
        }
    }
    None
}

pub fn builtin_plugins() -> Vec<PluginManifest> {
    vec![
        PluginManifest {
            id: "deezer-catalog".into(),
            name: "Catálogo global".into(),
            version: "1.0.0".into(),
            description: "Artistas, álbumes, tendencias, playlists públicas y recomendaciones sin API key.".into(),
            capabilities: vec!["catalog".into(), "artists".into(), "albums".into(), "playlists".into(), "charts".into()],
            platforms: vec!["linux".into(), "macos".into(), "windows".into(), "android".into()],
            binary: None,
            install_hint: "Incluido (no requiere binarios externos).".into(),
            homepage: None,
            default_enabled: true,
        },
        PluginManifest {
            id: "soundcloud-ext".into(),
            name: "Audio comunitario API".into(),
            version: "1.0.0".into(),
            description: "Búsqueda y reproducción progresiva/HLS de audio comunitario sin navegador.".into(),
            capabilities: vec!["streaming".into(), "search".into()],
            platforms: vec!["linux".into(), "macos".into(), "windows".into(), "android".into()],
            binary: None,
            install_hint: "Incluido (no requiere binarios externos).".into(),
            homepage: None,
            default_enabled: true,
        },
        PluginManifest {
            id: "musicbrainz-enrich".into(),
            name: "Metadatos y portadas HD".into(),
            version: "1.0.0".into(),
            description: "Enriquece etiquetas y carátulas locales desde bases abiertas (1 req/s).".into(),
            capabilities: vec!["enrich".into(), "covers".into(), "metadata".into()],
            platforms: vec!["linux".into(), "macos".into(), "windows".into()],
            binary: None,
            install_hint: "Incluido (sin binarios externos). Usa `ainsuca enrich`.".into(),
            homepage: Some("https://musicbrainz.org".into()),
            default_enabled: true,
        },
        PluginManifest {
            id: "yt-dlp".into(),
            name: "Extractor externo (yt-dlp)".into(),
            version: "1.0.0".into(),
            description: "Búsqueda y extracción opcional de audio/playlists externas mediante `yt-dlp` del sistema.".into(),
            capabilities: vec!["streaming".into(), "playlists".into(), "download".into()],
            platforms: vec!["linux".into(), "macos".into(), "windows".into()],
            binary: Some("yt-dlp".into()),
            install_hint: "Fedora: `sudo dnf install yt-dlp` · pipx: `pipx install yt-dlp`".into(),
            homepage: Some("https://github.com/yt-dlp/yt-dlp".into()),
            default_enabled: false,
        },
    ]
}

fn load_state(dir: &Path) -> PluginStateFile {
    let p = dir.join("state.json");
    fs::read_to_string(&p)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_state(dir: &Path, st: &PluginStateFile) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;
    let p = dir.join("state.json");
    let json = serde_json::to_string_pretty(st).unwrap_or_default();
    fs::write(p, json)
}

pub fn list_plugins_in(dir: &Path) -> Vec<PluginStatus> {
    let st = load_state(dir);
    let plat = current_platform();
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();

    let mut push_manifest = |m: PluginManifest, custom: bool| {
        if !seen.insert(m.id.clone()) {
            return;
        }
        let compatible = m.platforms.is_empty() || m.platforms.iter().any(|p| p == plat || p == "all");
        let bin_path = m.binary.as_deref().and_then(find_binary);
        let installed = match m.binary {
            Some(_) => bin_path.is_some(),
            None => true,
        };
        let enabled = st
            .enabled_overrides
            .get(&m.id)
            .copied()
            .unwrap_or(m.default_enabled);
        let active = compatible && installed && enabled;
        out.push(PluginStatus {
            manifest: m,
            installed,
            enabled,
            compatible,
            active,
            binary_path: bin_path.map(|p| p.to_string_lossy().into_owned()),
            custom,
        });
    };

    for m in builtin_plugins() {
        push_manifest(m, false);
    }

    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.extension().is_some_and(|e| e == "json")
                && p.file_name().is_some_and(|n| n != "state.json")
                && let Ok(raw) = fs::read_to_string(&p)
                && let Ok(m) = serde_json::from_str::<PluginManifest>(&raw)
            {
                push_manifest(m, true);
            }
        }
    }
    out
}

pub fn list_plugins() -> Vec<PluginStatus> {
    list_plugins_in(&default_plugins_dir())
}

pub fn set_plugin_enabled_in(dir: &Path, id: &str, enabled: bool) -> std::io::Result<()> {
    let mut st = load_state(dir);
    st.enabled_overrides.insert(id.trim().to_string(), enabled);
    save_state(dir, &st)
}

pub fn set_plugin_enabled(id: &str, enabled: bool) -> std::io::Result<()> {
    set_plugin_enabled_in(&default_plugins_dir(), id, enabled)
}

pub fn is_plugin_active(id: &str) -> bool {
    list_plugins().into_iter().any(|p| p.manifest.id == id && p.active)
}

pub fn install_plugin_manifest_in(dir: &Path, manifest: &PluginManifest) -> std::io::Result<PathBuf> {
    let safe_id: String = manifest
        .id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    if safe_id.is_empty() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "id de plugin inválido",
        ));
    }
    fs::create_dir_all(dir)?;
    let dest = dir.join(format!("{safe_id}.json"));
    let json = serde_json::to_string_pretty(manifest).map_err(std::io::Error::other)?;
    fs::write(&dest, json)?;
    Ok(dest)
}

pub fn remove_plugin_manifest_in(dir: &Path, id: &str) -> std::io::Result<bool> {
    let safe_id: String = id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    let dest = dir.join(format!("{safe_id}.json"));
    if dest.exists() {
        fs::remove_file(dest)?;
        Ok(true)
    } else {
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_plugin_manifest_lifecycle() {
        let dir = std::env::temp_dir().join(format!("ainsuca_plugins_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let custom = PluginManifest {
            id: "mi-fuente".into(),
            name: "Mi Fuente".into(),
            version: "0.1.0".into(),
            description: "Prueba".into(),
            capabilities: vec!["streaming".into()],
            platforms: vec!["all".into()],
            binary: None,
            install_hint: "Ninguno".into(),
            homepage: None,
            default_enabled: false,
        };
        install_plugin_manifest_in(&dir, &custom).unwrap();
        let list = list_plugins_in(&dir);
        assert!(list.iter().any(|p| p.manifest.id == "mi-fuente" && p.custom && !p.active));
        set_plugin_enabled_in(&dir, "mi-fuente", true).unwrap();
        assert!(list_plugins_in(&dir).iter().any(|p| p.manifest.id == "mi-fuente" && p.active));
        assert!(remove_plugin_manifest_in(&dir, "mi-fuente").unwrap());
        let _ = fs::remove_dir_all(&dir);
    }
}
