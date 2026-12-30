use std::sync::{OnceLock, RwLock};

use serde_json::Value;

use crate::http::{OnlineError, Result, get_json_with_user_agent, get_text_with_referer, is_http_url, url_encode};
use crate::streaming::{StreamingItem, StreamingKind};

const SC_UA: &str =
    "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36";

fn client_id_cache() -> &'static RwLock<Option<String>> {
    static CELL: OnceLock<RwLock<Option<String>>> = OnceLock::new();
    CELL.get_or_init(|| RwLock::new(None))
}

fn extract_client_id_from_js(js: &str) -> Option<String> {
    let marker = "client_id:\"";
    let mut rest = js;
    while let Some(pos) = rest.find(marker) {
        let after = &rest[pos + marker.len()..];
        if let Some(end) = after.find('"') {
            let candidate = &after[..end];
            if (20..=40).contains(&candidate.len())
                && candidate.bytes().all(|b| b.is_ascii_alphanumeric())
            {
                return Some(candidate.to_string());
            }
        }
        rest = after;
    }
    None
}

fn resolve_client_id(force_refresh: bool) -> Result<String> {
    if !force_refresh
        && let Ok(g) = client_id_cache().read()
        && let Some(ref cid) = *g
    {
        return Ok(cid.clone());
    }
    let page = get_text_with_referer("https://soundcloud.com/discover", Some("https://soundcloud.com/"))?;
    let mut scripts = Vec::new();
    let mut rest = page.as_str();
    while let Some(idx) = rest.find("https://a-v2.sndcdn.com/assets/") {
        let after = &rest[idx..];
        if let Some(end) = after.find(".js") {
            let u = &after[..end + 3];
            if !u.contains('"') && !u.contains('<') {
                scripts.push(u.to_string());
            }
            rest = &after[end + 3..];
        } else {
            break;
        }
    }
    for script_url in scripts.into_iter().rev().take(6) {
        if let Ok(js) = get_text_with_referer(&script_url, Some("https://soundcloud.com/"))
            && let Some(cid) = extract_client_id_from_js(&js)
        {
            if let Ok(mut g) = client_id_cache().write() {
                *g = Some(cid.clone());
            }
            return Ok(cid);
        }
    }
    Err(OnlineError::Http(
        "no se pudo obtener client_id público de SoundCloud".into(),
    ))
}

pub fn search_soundcloud_tracks(query: &str, limit: usize) -> Result<Vec<StreamingItem>> {
    let q = if query.trim().is_empty() {
        "electronica indie"
    } else {
        query.trim()
    };
    let lim = limit.clamp(1, 40);
    let mut cid = resolve_client_id(false)?;
    let url = format!(
        "https://api-v2.soundcloud.com/search/tracks?q={}&limit={lim}&client_id={}",
        url_encode(q),
        url_encode(&cid)
    );
    let v: Value = match get_json_with_user_agent(&url, SC_UA) {
        Ok(ok) => ok,
        Err(_) => {
            cid = resolve_client_id(true)?;
            let retry_url = format!(
                "https://api-v2.soundcloud.com/search/tracks?q={}&limit={lim}&client_id={}",
                url_encode(q),
                url_encode(&cid)
            );
            get_json_with_user_agent(&retry_url, SC_UA)?
        }
    };

    let mut out = Vec::new();
    if let Some(col) = v.get("collection").and_then(|x| x.as_array()) {
        for t in col {
            let Some(trans) = t
                .get("media")
                .and_then(|m| m.get("transcodings"))
                .and_then(|a| a.as_array())
            else {
                continue;
            };
            let mut progressive = None;
            let mut hls = None;
            for tr in trans {
                let Some(tu) = tr.get("url").and_then(|x| x.as_str()) else {
                    continue;
                };
                if !is_http_url(tu) {
                    continue;
                }
                let proto = tr
                    .get("format")
                    .and_then(|f| f.get("protocol"))
                    .and_then(|x| x.as_str())
                    .unwrap_or("");
                if proto == "progressive" && progressive.is_none() {
                    progressive = Some(tu.to_string());
                } else if proto == "hls" && hls.is_none() {
                    hls = Some(tu.to_string());
                }
            }
            let Some(best_trans) = progressive.or(hls) else {
                continue;
            };
            let id = t.get("id").and_then(|x| x.as_u64()).unwrap_or(0);
            let title = t
                .get("title")
                .and_then(|x| x.as_str())
                .unwrap_or("SoundCloud")
                .to_string();
            let artist = t
                .get("user")
                .and_then(|u| u.get("username"))
                .and_then(|x| x.as_str())
                .unwrap_or("SoundCloud")
                .to_string();
            let genre = t
                .get("genre")
                .and_then(|x| x.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("SoundCloud")
                .to_string();
            let art = t
                .get("artwork_url")
                .and_then(|x| x.as_str())
                .or_else(|| {
                    t.get("user")
                        .and_then(|u| u.get("avatar_url"))
                        .and_then(|x| x.as_str())
                })
                .map(|s| s.replace("-large.", "-t500x500."))
                .filter(|u| is_http_url(u));
            out.push(StreamingItem {
                id: format!("sc:{id}"),
                source: "SoundCloud".into(),
                kind: StreamingKind::Track,
                title,
                artist,
                meta: genre,
                duration_ms: t.get("duration").and_then(|x| x.as_u64()),
                artwork_url: art,
                stream_url: Some(format!("sc-transcode:{best_trans}")),
                referer: Some("https://soundcloud.com/".into()),
                user_agent: Some(SC_UA.into()),
            });
        }
    }
    Ok(out)
}

pub fn resolve_soundcloud_stream(transcoding_url: &str) -> Result<String> {
    let raw_url = transcoding_url
        .strip_prefix("sc-transcode:")
        .unwrap_or(transcoding_url);
    if !is_http_url(raw_url) {
        return Err(OnlineError::Http("URL de transcodificación SoundCloud inválida".into()));
    }
    let cid = resolve_client_id(false)?;
    let sep = if raw_url.contains('?') { '&' } else { '?' };
    let url = format!("{raw_url}{sep}client_id={}", url_encode(&cid));
    let v: Value = get_json_with_user_agent(&url, SC_UA)?;
    let resolved = v
        .get("url")
        .and_then(|x| x.as_str())
        .filter(|u| is_http_url(u))
        .ok_or_else(|| OnlineError::Http("stream de SoundCloud vacío".into()))?;
    Ok(resolved.to_string())
}
