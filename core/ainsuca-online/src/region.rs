use std::time::Duration;

const BLOCKED_COUNTRY: &str = "IL";

/// Evalúa si el locale o zona horaria local corresponde a la región restringida (`IL`).
pub fn is_restricted_region_hint(locale: Option<&str>, tz: Option<&str>) -> bool {
    if let Some(t) = tz {
        let low = t.trim().to_ascii_lowercase();
        if low == "asia/jerusalem" || low == "asia/tel_aviv" {
            return true;
        }
    }
    if let Some(loc) = locale {
        let norm = loc.trim().to_ascii_lowercase().replace('_', "-");
        for part in norm.split([':', ';', '.']) {
            let base = part.trim();
            if base == "il"
                || base.ends_with("-il")
                || base.contains("-il-")
                || base.starts_with("he-il")
            {
                return true;
            }
        }
    }
    false
}

fn system_locale_hint() -> Option<String> {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetUserDefaultLocaleName(lp_locale_name: *mut u16, cch_locale_name: i32) -> i32;
        }
        let mut buf = [0u16; 85];
        let len = unsafe { GetUserDefaultLocaleName(buf.as_mut_ptr(), buf.len() as i32) };
        if len > 1 {
            return Some(String::from_utf16_lossy(&buf[..(len as usize - 1)]));
        }
    }
    for var in ["LC_ALL", "LC_MESSAGES", "LANG", "LANGUAGE"] {
        if let Ok(v) = std::env::var(var)
            && !v.trim().is_empty()
        {
            return Some(v);
        }
    }
    None
}

fn system_tz_hint() -> Option<String> {
    if let Ok(tz) = std::env::var("TZ")
        && !tz.trim().is_empty()
    {
        return Some(tz);
    }
    #[cfg(unix)]
    if let Ok(link) = std::fs::read_link("/etc/localtime") {
        let s = link.to_string_lossy();
        if let Some((_, rest)) = s.split_once("zoneinfo/") {
            return Some(rest.to_string());
        }
    }
    None
}

/// Comprobación rápida local (sin red) para determinar si la región está restringida.
pub fn is_region_restricted_offline() -> bool {
    let loc = system_locale_hint();
    let tz = system_tz_hint();
    is_restricted_region_hint(loc.as_deref(), tz.as_deref())
}

/// Comprobación geo-IP ligera (`api.country.is`, timeout corto). Falla abierto si no hay red.
pub fn is_region_restricted_online() -> bool {
    if is_region_restricted_offline() {
        return true;
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_millis(2500)))
        .build()
        .into();
    let Ok(mut resp) = agent.get("https://api.country.is/").call() else {
        return false;
    };
    let Ok(body) = resp.body_mut().read_to_string() else {
        return false;
    };
    let Ok(val) = serde_json::from_str::<serde_json::Value>(&body) else {
        return false;
    };
    val.get("country")
        .and_then(|v| v.as_str())
        .is_some_and(|c| c.trim().eq_ignore_ascii_case(BLOCKED_COUNTRY))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_restricted_timezone_and_locale() {
        assert!(is_restricted_region_hint(None, Some("Asia/Jerusalem")));
        assert!(is_restricted_region_hint(None, Some("Asia/Tel_Aviv")));
        assert!(is_restricted_region_hint(Some("he_IL.UTF-8"), None));
        assert!(is_restricted_region_hint(Some("en-IL"), None));
        assert!(is_restricted_region_hint(Some("ar-IL"), None));
        assert!(!is_restricted_region_hint(Some("es_CO.UTF-8"), Some("America/Bogota")));
        assert!(!is_restricted_region_hint(Some("en_US.UTF-8"), Some("UTC")));
        assert!(!is_restricted_region_hint(Some("pt_BR.UTF-8"), Some("America/Sao_Paulo")));
    }
}
