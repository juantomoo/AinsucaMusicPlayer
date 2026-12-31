use std::collections::HashMap;
use std::sync::{OnceLock, RwLock};

const ES_JSON: &str = include_str!("../locales/es.json");
const EN_JSON: &str = include_str!("../locales/en.json");
const PT_JSON: &str = include_str!("../locales/pt.json");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LangPref {
    #[default]
    Auto,
    Es,
    En,
    Pt,
}

impl LangPref {
    pub const ALL: [LangPref; 4] = [LangPref::Auto, LangPref::Es, LangPref::En, LangPref::Pt];

    pub fn key(self) -> &'static str {
        match self {
            LangPref::Auto => "auto",
            LangPref::Es => "es",
            LangPref::En => "en",
            LangPref::Pt => "pt",
        }
    }

    pub fn from_key(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "es" => LangPref::Es,
            "en" => LangPref::En,
            "pt" | "pt-br" | "pt-pt" | "pt_br" => LangPref::Pt,
            _ => LangPref::Auto,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            LangPref::Auto => t("settings.lang_auto"),
            LangPref::Es => "Español",
            LangPref::En => "English",
            LangPref::Pt => "Português",
        }
    }

    pub fn resolve(self) -> EffectiveLang {
        match self {
            LangPref::Es => EffectiveLang::Es,
            LangPref::En => EffectiveLang::En,
            LangPref::Pt => EffectiveLang::Pt,
            LangPref::Auto => detect_system_lang(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EffectiveLang {
    Es,
    En,
    Pt,
}

impl EffectiveLang {
    pub fn code(self) -> &'static str {
        match self {
            EffectiveLang::Es => "es",
            EffectiveLang::En => "en",
            EffectiveLang::Pt => "pt",
        }
    }
}

struct Catalogs {
    es: HashMap<String, String>,
    en: HashMap<String, String>,
    pt: HashMap<String, String>,
}

fn parse_map(raw: &str) -> HashMap<String, String> {
    serde_json::from_str::<HashMap<String, String>>(raw).unwrap_or_default()
}

fn catalogs() -> &'static Catalogs {
    static CELLS: OnceLock<Catalogs> = OnceLock::new();
    CELLS.get_or_init(|| Catalogs {
        es: parse_map(ES_JSON),
        en: parse_map(EN_JSON),
        pt: parse_map(PT_JSON),
    })
}

fn pref_lock() -> &'static RwLock<LangPref> {
    static CELL: OnceLock<RwLock<LangPref>> = OnceLock::new();
    CELL.get_or_init(|| RwLock::new(LangPref::Auto))
}

#[cfg(windows)]
fn detect_windows_lang() -> Option<EffectiveLang> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetUserDefaultLocaleName(lp_locale_name: *mut u16, cch_locale_name: i32) -> i32;
    }
    let mut buf = [0u16; 85];
    let len = unsafe { GetUserDefaultLocaleName(buf.as_mut_ptr(), buf.len() as i32) };
    if len <= 1 {
        return None;
    }
    let loc = String::from_utf16_lossy(&buf[..(len as usize - 1)]).to_ascii_lowercase();
    if loc.starts_with("es") {
        Some(EffectiveLang::Es)
    } else if loc.starts_with("pt") {
        Some(EffectiveLang::Pt)
    } else if loc.starts_with("en") {
        Some(EffectiveLang::En)
    } else {
        None
    }
}

/// Detecta el idioma del entorno (POSIX `LC_*`/`LANG` y Win32 `GetUserDefaultLocaleName`).
pub fn detect_system_lang() -> EffectiveLang {
    #[cfg(windows)]
    if let Some(lang) = detect_windows_lang() {
        return lang;
    }
    for var in ["LC_ALL", "LC_MESSAGES", "LANG", "LANGUAGE"] {
        if let Ok(val) = std::env::var(var) {
            let trimmed = val.trim().to_ascii_lowercase();
            if trimmed.is_empty() || trimmed == "c" || trimmed == "posix" {
                continue;
            }
            if trimmed.starts_with("es") {
                return EffectiveLang::Es;
            }
            if trimmed.starts_with("pt") {
                return EffectiveLang::Pt;
            }
            if trimmed.starts_with("en") {
                return EffectiveLang::En;
            }
        }
    }
    EffectiveLang::Es
}

pub fn set_lang_pref(pref: LangPref) {
    if let Ok(mut g) = pref_lock().write() {
        *g = pref;
    }
}

pub fn current_pref() -> LangPref {
    pref_lock().read().map(|g| *g).unwrap_or_default()
}

pub fn current_effective() -> EffectiveLang {
    current_pref().resolve()
}

/// Traduce una clave con fallback automático a español.
pub fn t(key: &'static str) -> &'static str {
    let cats = catalogs();
    let eff = current_effective();
    let primary = match eff {
        EffectiveLang::Es => &cats.es,
        EffectiveLang::En => &cats.en,
        EffectiveLang::Pt => &cats.pt,
    };
    if let Some(s) = primary.get(key) {
        return s.as_str();
    }
    if let Some(s) = cats.es.get(key) {
        return s.as_str();
    }
    key
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locale_files_have_identical_keys() {
        let es = parse_map(ES_JSON);
        let en = parse_map(EN_JSON);
        let pt = parse_map(PT_JSON);
        assert!(!es.is_empty());
        for k in es.keys() {
            assert!(en.contains_key(k), "missing key in en.json: {k}");
            assert!(pt.contains_key(k), "missing key in pt.json: {k}");
        }
        assert_eq!(es.len(), en.len(), "en.json key count mismatch");
        assert_eq!(es.len(), pt.len(), "pt.json key count mismatch");
    }

    #[test]
    fn spanish_never_uses_temas_label() {
        let es = parse_map(ES_JSON);
        assert_eq!(es.get("nav.tracks").map(String::as_str), Some("Canciones"));
        assert!(!es.values().any(|v| v.to_lowercase().contains("temas")));
    }
}
