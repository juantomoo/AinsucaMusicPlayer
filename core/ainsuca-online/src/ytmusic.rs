use std::process::Command;

use serde_json::{Value, json};

use crate::http::{OnlineError, Result, is_http_url, post_json_body};
use crate::plugins::find_binary;
use crate::streaming::{StreamingItem, StreamingKind};

const INNERTUBE_URL: &str = "https://music.youtube.com/youtubei/v1/search?prettyPrint=false";
const INNERTUBE_UA: &str =
    "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36";

fn collect_runs_text(v: Option<&Value>) -> String {
    v.and_then(|x| x.get("runs"))
        .and_then(|r| r.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|it| it.get("text").and_then(|t| t.as_str()))
                .collect::<String>()
        })
        .unwrap_or_default()
}

fn parse_duration_text(raw: &str) -> Option<u64> {
    let parts: Vec<u64> = raw
        .trim()
        .split(':')
        .filter_map(|p| p.trim().parse::<u64>().ok())
        .collect();
    match parts.as_slice() {
        [m, s] => Some((m * 60 + s) * 1000),
        [h, m, s] => Some((h * 3600 + m * 60 + s) * 1000),
        _ => None,
    }
}

fn walk_music_items(val: &Value, out: &mut Vec<StreamingItem>, limit: usize) {
    if out.len() >= limit {
        return;
    }
    if let Some(obj) = val.as_object() {
        if let Some(item) = obj.get("musicResponsiveListItemRenderer") {
            let video_id = item
                .get("playlistItemData")
                .and_then(|p| p.get("videoId"))
                .and_then(|v| v.as_str())
                .or_else(|| {
                    item.get("overlay")
                        .and_then(|o| o.pointer("/musicItemThumbnailOverlayRenderer/content/musicPlayButtonRenderer/playNavigationEndpoint/watchEndpoint/videoId"))
                        .and_then(|v| v.as_str())
                });
            if let Some(vid) = video_id
                && vid.len() >= 8
                && vid.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
            {
                let cols = item
                    .get("flexColumns")
                    .and_then(|f| f.as_array())
                    .cloned()
                    .unwrap_or_default();
                let title = cols
                    .first()
                    .and_then(|c| c.pointer("/musicResponsiveListItemFlexColumnRenderer/text"))
                    .map(|t| collect_runs_text(Some(t)))
                    .unwrap_or_default();
                let subtitle = cols
                    .get(1)
                    .and_then(|c| c.pointer("/musicResponsiveListItemFlexColumnRenderer/text"))
                    .map(|t| collect_runs_text(Some(t)))
                    .unwrap_or_default();
                let mut parts = subtitle.split(" • ").map(str::trim);
                let first_p = parts.next().unwrap_or("");
                let (artist, meta, dur_str) = if matches!(first_p, "Song" | "Canción" | "Video") {
                    (
                        parts.next().unwrap_or("YouTube Music").to_string(),
                        parts.next().unwrap_or("YouTube Music").to_string(),
                        parts.next().unwrap_or(""),
                    )
                } else {
                    (
                        if first_p.is_empty() { "YouTube Music".to_string() } else { first_p.to_string() },
                        parts.next().unwrap_or("YouTube Music").to_string(),
                        parts.next().unwrap_or(""),
                    )
                };
                let art = item
                    .pointer("/thumbnail/musicThumbnailRenderer/thumbnail/thumbnails")
                    .and_then(|a| a.as_array())
                    .and_then(|a| a.last())
                    .and_then(|t| t.get("url"))
                    .and_then(|u| u.as_str())
                    .filter(|u| is_http_url(u))
                    .map(ToString::to_string);
                if !title.is_empty() {
                    out.push(StreamingItem {
                        id: format!("yt:{vid}"),
                        source: "YouTube Music".into(),
                        kind: StreamingKind::Track,
                        title,
                        artist,
                        meta,
                        duration_ms: parse_duration_text(dur_str),
                        artwork_url: art,
                        stream_url: Some(format!("ytdlp:{vid}")),
                        referer: None,
                        user_agent: None,
                    });
                }
            }
            return;
        }
        for v in obj.values() {
            walk_music_items(v, out, limit);
            if out.len() >= limit {
                return;
            }
        }
    } else if let Some(arr) = val.as_array() {
        for v in arr {
            walk_music_items(v, out, limit);
            if out.len() >= limit {
                return;
            }
        }
    }
}

/// Busca canciones en YouTube Music usando InnerTube `WEB_REMIX` (sin Python ni API key).
pub fn search_ytmusic(query: &str, limit: usize) -> Result<Vec<StreamingItem>> {
    let q = query.trim();
    if q.is_empty() {
        return Err(OnlineError::Empty);
    }
    let body = json!({
        "context": {
            "client": {
                "clientName": "WEB_REMIX",
                "clientVersion": "1.20240724.01.00",
                "hl": "es",
                "gl": "CO"
            }
        },
        "query": q,
        "params": "EgWKAQIIAWoKEAMQBBAJEAoQBQ%3D%3D"
    })
    .to_string();

    let v: Value = post_json_body(
        INNERTUBE_URL,
        &body,
        Some("https://music.youtube.com/"),
        Some(INNERTUBE_UA),
    )?;
    let mut items = Vec::new();
    walk_music_items(&v, &mut items, limit.clamp(1, 30));
    Ok(items)
}

/// Resuelve la URL directa de audio mediante el binario opcional `yt-dlp` del sistema.
pub fn resolve_ytdlp_stream(video_id_or_url: &str) -> Result<String> {
    let Some(bin) = find_binary("yt-dlp") else {
        return Err(OnlineError::Http(
            "plugin yt-dlp no instalado en este dispositivo".into(),
        ));
    };
    let target = if let Some(vid) = video_id_or_url.strip_prefix("ytdlp:") {
        format!("https://www.youtube.com/watch?v={vid}")
    } else if is_http_url(video_id_or_url) {
        video_id_or_url.to_string()
    } else {
        format!("https://www.youtube.com/watch?v={video_id_or_url}")
    };

    let output = Command::new(bin)
        .args(["--no-warnings", "--no-playlist", "-f", "bestaudio", "-g", &target])
        .output()
        .map_err(|e| OnlineError::Http(format!("no se pudo ejecutar yt-dlp: {e}")))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(OnlineError::Http(format!(
            "yt-dlp falló: {}",
            stderr.lines().next().unwrap_or("error")
        )));
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    stdout
        .lines()
        .map(str::trim)
        .find(|l| is_http_url(l))
        .map(ToString::to_string)
        .ok_or_else(|| OnlineError::Http("yt-dlp no devolvió URL de audio".into()))
}

/// Extrae canciones de una playlist pública de YouTube/YTMusic usando `yt-dlp`.
pub fn fetch_ytdlp_playlist(url: &str, limit: usize) -> Result<Vec<StreamingItem>> {
    if !is_http_url(url) {
        return Err(OnlineError::Http("URL de playlist inválida".into()));
    }
    let Some(bin) = find_binary("yt-dlp") else {
        return Err(OnlineError::Http(
            "plugin yt-dlp no instalado en este dispositivo".into(),
        ));
    };
    let output = Command::new(bin)
        .args([
            "--no-warnings",
            "--flat-playlist",
            "--dump-json",
            "--playlist-end",
            &limit.clamp(1, 200).to_string(),
            url,
        ])
        .output()
        .map_err(|e| OnlineError::Http(format!("no se pudo ejecutar yt-dlp: {e}")))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(OnlineError::Http(format!(
            "yt-dlp falló: {}",
            stderr.lines().next().unwrap_or("error")
        )));
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut out = Vec::new();
    for line in stdout.lines() {
        if let Ok(v) = serde_json::from_str::<Value>(line) {
            let Some(id) = v.get("id").and_then(|x| x.as_str()) else {
                continue;
            };
            let title = v
                .get("title")
                .and_then(|x| x.as_str())
                .unwrap_or(id)
                .to_string();
            let artist = v
                .get("uploader")
                .or_else(|| v.get("channel"))
                .and_then(|x| x.as_str())
                .unwrap_or("YouTube")
                .to_string();
            let dur_ms = v
                .get("duration")
                .and_then(|x| x.as_f64())
                .map(|s| (s * 1000.0) as u64);
            let art = v
                .get("thumbnails")
                .and_then(|t| t.as_array())
                .and_then(|a| a.last())
                .and_then(|t| t.get("url"))
                .and_then(|u| u.as_str())
                .filter(|u| is_http_url(u))
                .map(ToString::to_string);
            out.push(StreamingItem {
                id: format!("yt:{id}"),
                source: "YouTube Music".into(),
                kind: StreamingKind::Track,
                title,
                artist,
                meta: "Playlist YT".into(),
                duration_ms: dur_ms,
                artwork_url: art,
                stream_url: Some(format!("ytdlp:{id}")),
                referer: None,
                user_agent: None,
            });
        }
    }
    Ok(out)
}
