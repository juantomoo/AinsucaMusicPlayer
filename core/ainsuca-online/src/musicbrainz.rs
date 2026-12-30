use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::http::{OnlineError, Result, get_json, get_json_with_user_agent, is_http_url, url_encode};

const MB_USER_AGENT: &str =
    "Ainsuca/0.1.0-alpha.0 (https://github.com/juantomoo/AinsucaMusicPlayer)";

/// Respeta estrictamente el límite oficial de MusicBrainz (1 petición / segundo).
fn wait_mb_rate_limit() {
    static LAST: OnceLock<Mutex<Option<Instant>>> = OnceLock::new();
    let lock = LAST.get_or_init(|| Mutex::new(None));
    if let Ok(mut guard) = lock.lock() {
        if let Some(prev) = *guard {
            let elapsed = prev.elapsed();
            let min_gap = Duration::from_millis(1100);
            if elapsed < min_gap {
                std::thread::sleep(min_gap - elapsed);
            }
        }
        *guard = Some(Instant::now());
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecordingMatch {
    pub mbid: String,
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub release_id: Option<String>,
    pub year: Option<u32>,
    pub genre: Option<String>,
    pub duration_ms: Option<u64>,
    pub isrc: Option<String>,
}

pub fn search_musicbrainz_recording(artist: &str, title: &str) -> Result<RecordingMatch> {
    let a = artist.trim();
    let t = title.trim();
    if a.is_empty() && t.is_empty() {
        return Err(OnlineError::Empty);
    }
    wait_mb_rate_limit();
    let query = format!(
        "recording:\"{}\" AND artist:\"{}\"",
        t.replace('"', ""),
        a.replace('"', "")
    );
    let url = format!(
        "https://musicbrainz.org/ws/2/recording/?query={}&fmt=json&limit=3",
        url_encode(&query)
    );
    let v: Value = get_json_with_user_agent(&url, MB_USER_AGENT)?;
    let rec = v
        .get("recordings")
        .and_then(|x| x.as_array())
        .and_then(|arr| arr.first())
        .ok_or(OnlineError::Empty)?;

    let mbid = rec
        .get("id")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    let rec_title = rec
        .get("title")
        .and_then(|x| x.as_str())
        .unwrap_or(t)
        .to_string();
    let rec_artist = rec
        .get("artist-credit")
        .and_then(|x| x.as_array())
        .and_then(|arr| arr.first())
        .and_then(|ac| ac.get("name"))
        .and_then(|x| x.as_str())
        .unwrap_or(a)
        .to_string();
    let first_release = rec
        .get("releases")
        .and_then(|x| x.as_array())
        .and_then(|arr| arr.first());
    let release_id = first_release
        .and_then(|r| r.get("id"))
        .and_then(|x| x.as_str())
        .map(ToString::to_string);
    let album = first_release
        .and_then(|r| r.get("title"))
        .and_then(|x| x.as_str())
        .map(ToString::to_string);
    let year = first_release
        .and_then(|r| r.get("date"))
        .and_then(|x| x.as_str())
        .and_then(|d| d.get(0..4))
        .and_then(|y| y.parse::<u32>().ok());
    let genre = rec
        .get("tags")
        .and_then(|x| x.as_array())
        .and_then(|arr| {
            arr.iter()
                .max_by_key(|t| t.get("count").and_then(|c| c.as_i64()).unwrap_or(0))
                .and_then(|t| t.get("name"))
                .and_then(|n| n.as_str())
        })
        .map(ToString::to_string);
    let isrc = rec
        .get("isrcs")
        .and_then(|x| x.as_array())
        .and_then(|arr| arr.first())
        .and_then(|x| x.as_str())
        .map(ToString::to_string);
    let duration_ms = rec.get("length").and_then(|x| x.as_u64());

    Ok(RecordingMatch {
        mbid,
        title: rec_title,
        artist: rec_artist,
        album,
        release_id,
        year,
        genre,
        duration_ms,
        isrc,
    })
}

pub fn fetch_cover_art_archive(release_id: &str) -> Option<String> {
    let rid = release_id.trim();
    if rid.is_empty() || !rid.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
        return None;
    }
    wait_mb_rate_limit();
    let url = format!("https://coverartarchive.org/release/{rid}");
    let v: Value = get_json_with_user_agent(&url, MB_USER_AGENT).ok()?;
    let images = v.get("images")?.as_array()?;
    let best = images
        .iter()
        .find(|im| im.get("front").and_then(|x| x.as_bool()) == Some(true))
        .or_else(|| images.first())?;
    best.get("thumbnails")
        .and_then(|th| th.get("large").or_else(|| th.get("1200")))
        .or_else(|| best.get("image"))
        .and_then(|x| x.as_str())
        .filter(|u| is_http_url(u))
        .map(ToString::to_string)
}

/// Fallback público y sin API key para carátulas HD (1200×1200).
pub fn fetch_itunes_cover(artist: &str, title_or_album: &str) -> Option<String> {
    let q = format!("{} {}", artist.trim(), title_or_album.trim());
    if q.trim().is_empty() {
        return None;
    }
    let url = format!(
        "https://itunes.apple.com/search?term={}&media=music&entity=song&limit=3",
        url_encode(&q)
    );
    let v: Value = get_json(&url).ok()?;
    let first = v.get("results")?.as_array()?.first()?;
    let raw = first.get("artworkUrl100")?.as_str()?;
    let hd = raw.replace("100x100bb", "1200x1200bb").replace("100x100", "1200x1200");
    if is_http_url(&hd) { Some(hd) } else { None }
}
