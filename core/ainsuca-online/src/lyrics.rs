use serde::{Deserialize, Serialize};

use crate::http::{Result, get_json, url_encode};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LyricCue {
    pub time_ms: u64,
    pub text: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LyricsResult {
    pub found: bool,
    pub synced: bool,
    pub matched_title: String,
    pub matched_artist: String,
    pub matched_album: String,
    pub duration_secs: Option<u64>,
    pub raw_lrc: String,
    pub cues: Vec<LyricCue>,
    pub plain_lines: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct LrcLibRecord {
    #[serde(rename = "trackName")]
    track_name: Option<String>,
    #[serde(rename = "artistName")]
    artist_name: Option<String>,
    #[serde(rename = "albumName")]
    album_name: Option<String>,
    duration: Option<f64>,
    #[serde(rename = "syncedLyrics")]
    synced_lyrics: Option<String>,
    #[serde(rename = "plainLyrics")]
    plain_lyrics: Option<String>,
}

/// Parsea texto LRC (`[mm:ss.xx] línea`) en cues ordenados por tiempo en milisegundos.
pub fn parse_lrc(lrc: &str) -> Vec<LyricCue> {
    let mut cues = Vec::new();
    for raw_line in lrc.lines() {
        let mut rest = raw_line.trim();
        let mut timestamps = Vec::new();
        while let Some(stripped) = rest.strip_prefix('[') {
            let Some((tag, after)) = stripped.split_once(']') else {
                break;
            };
            if let Some(ms) = parse_lrc_timestamp(tag) {
                timestamps.push(ms);
                rest = after.trim();
            } else {
                break;
            }
        }
        if timestamps.is_empty() {
            continue;
        }
        let text = rest.trim().to_string();
        if text.is_empty() {
            continue;
        }
        for time_ms in timestamps {
            cues.push(LyricCue {
                time_ms,
                text: text.clone(),
            });
        }
    }
    cues.sort_by_key(|c| c.time_ms);
    cues
}

/// Serializa una lista de cues a formato LRC estándar (`[mm:ss.xx] texto`).
pub fn format_lrc(cues: &[LyricCue]) -> String {
    let mut out = String::with_capacity(cues.len() * 48);
    for c in cues {
        let mins = c.time_ms / 60_000;
        let secs = (c.time_ms % 60_000) / 1_000;
        let centis = (c.time_ms % 1_000) / 10;
        out.push_str(&format!("[{mins:02}:{secs:02}.{centis:02}] {}\n", c.text));
    }
    out
}

/// Construye un `LyricsResult` desde texto escrito o editado por el usuario (LRC o texto plano).
pub fn lyrics_from_raw_text(raw: &str, title: &str, artist: &str) -> LyricsResult {
    let cues = parse_lrc(raw);
    let plain_lines: Vec<String> = raw
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect();
    let synced = !cues.is_empty();
    let found = synced || !plain_lines.is_empty();
    LyricsResult {
        found,
        synced,
        matched_title: title.to_string(),
        matched_artist: artist.to_string(),
        matched_album: String::new(),
        duration_secs: None,
        raw_lrc: raw.to_string(),
        cues,
        plain_lines,
    }
}

fn parse_lrc_timestamp(tag: &str) -> Option<u64> {
    let (mins_s, secs_s) = tag.split_once(':')?;
    let mins: u64 = mins_s.trim().parse().ok()?;
    let secs: f64 = secs_s.trim().parse().ok()?;
    if !secs.is_finite() || secs < 0.0 {
        return None;
    }
    Some(mins * 60_000 + (secs * 1000.0).round() as u64)
}

fn is_metadata_paren(content: &str) -> bool {
    let low = content.to_lowercase();
    const TAGS: &[&str] = &[
        "feat", "ft.", "remaster", "live", "edit", "version", "mix", "mono", "stereo", "bonus",
        "deluxe", "acoustic", "official", "audio", "video", "lyrics", "lyric", "hd", "4k",
        "explicit", "clean", "radio", "album", "original", "demo",
    ];
    if TAGS.iter().any(|t| low.contains(t)) {
        return true;
    }
    let digits_only = low.trim();
    digits_only.len() == 4 && digits_only.chars().all(|c| c.is_ascii_digit())
}

fn clean_term(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '(' || chars[i] == '[' {
            let close = if chars[i] == '(' { ')' } else { ']' };
            if let Some(rel_end) = chars[i + 1..].iter().position(|&c| c == close) {
                let inner: String = chars[i + 1..i + 1 + rel_end].iter().collect();
                if is_metadata_paren(&inner) {
                    i += rel_end + 2;
                    continue;
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn record_to_result(rec: LrcLibRecord) -> LyricsResult {
    let raw_lrc = rec
        .synced_lyrics
        .clone()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| rec.plain_lyrics.clone())
        .unwrap_or_default();
    let cues = rec
        .synced_lyrics
        .as_deref()
        .map(parse_lrc)
        .unwrap_or_default();
    let plain_lines: Vec<String> = rec
        .plain_lyrics
        .as_deref()
        .map(|p| {
            p.lines()
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty())
                .collect()
        })
        .unwrap_or_default();
    let synced = !cues.is_empty();
    let found = synced || !plain_lines.is_empty();
    LyricsResult {
        found,
        synced,
        matched_title: rec.track_name.unwrap_or_default(),
        matched_artist: rec.artist_name.unwrap_or_default(),
        matched_album: rec.album_name.unwrap_or_default(),
        duration_secs: rec.duration.map(|d| d.max(0.0).round() as u64),
        raw_lrc,
        cues,
        plain_lines,
    }
}

/// Busca letras en LRCLIB siguiendo la estrategia en cascada (solo si `artist` y `title` son fiables).
pub fn fetch_lrclib_lyrics(title: &str, artist: &str) -> Result<LyricsResult> {
    fetch_lrclib_lyrics_with_duration(title, artist, None)
}

/// Igual que `fetch_lrclib_lyrics`, priorizando coincidencias cercanas a `duration_secs`.
pub fn fetch_lrclib_lyrics_with_duration(
    title: &str,
    artist: &str,
    duration_secs: Option<u64>,
) -> Result<LyricsResult> {
    let clean_title = clean_term(title);
    let clean_artist = clean_term(artist);

    if !clean_title.is_empty() && !clean_artist.is_empty() {
        let exact_url = format!(
            "https://lrclib.net/api/get?track_name={}&artist_name={}",
            url_encode(&clean_title),
            url_encode(&clean_artist)
        );
        if let Ok(rec) = get_json::<LrcLibRecord>(&exact_url) {
            let res = record_to_result(rec);
            if res.found {
                return Ok(res);
            }
        }

        let search_fields = format!(
            "https://lrclib.net/api/search?track_name={}&artist_name={}",
            url_encode(&clean_title),
            url_encode(&clean_artist)
        );
        if let Ok(list) = get_json::<Vec<LrcLibRecord>>(&search_fields)
            && let Some(best) = pick_best(list, &clean_artist, duration_secs)
        {
            return Ok(record_to_result(best));
        }

        let search_q = format!(
            "https://lrclib.net/api/search?q={}",
            url_encode(&format!("{clean_artist} {clean_title}"))
        );
        if let Ok(list) = get_json::<Vec<LrcLibRecord>>(&search_q)
            && let Some(best) = pick_best(list, &clean_artist, duration_secs)
        {
            return Ok(record_to_result(best));
        }
    }

    if !clean_title.is_empty() {
        let search_title = format!(
            "https://lrclib.net/api/search?q={}",
            url_encode(&clean_title)
        );
        if let Ok(list) = get_json::<Vec<LrcLibRecord>>(&search_title)
            && let Some(best) = pick_best(list, &clean_artist, duration_secs)
        {
            return Ok(record_to_result(best));
        }
    }

    Ok(LyricsResult::default())
}

/// Devuelve múltiples candidatos de LRCLIB para que el usuario elija manualmente la letra correcta.
pub fn fetch_lrclib_candidates(query: &str) -> Result<Vec<LyricsResult>> {
    let q = clean_term(query);
    if q.is_empty() {
        return Ok(Vec::new());
    }
    let url = format!("https://lrclib.net/api/search?q={}", url_encode(&q));
    let list: Vec<LrcLibRecord> = get_json(&url)?;
    let mut results: Vec<LyricsResult> = list
        .into_iter()
        .map(record_to_result)
        .filter(|r| r.found)
        .take(15)
        .collect();
    results.sort_by(|a, b| b.synced.cmp(&a.synced));
    Ok(results)
}

fn pick_best(
    list: Vec<LrcLibRecord>,
    wanted_artist: &str,
    duration_secs: Option<u64>,
) -> Option<LrcLibRecord> {
    let wanted = wanted_artist.to_lowercase();
    let mut scored: Vec<(u8, LrcLibRecord)> = list
        .into_iter()
        .filter(|r| {
            r.synced_lyrics.as_deref().is_some_and(|s| !s.trim().is_empty())
                || r.plain_lyrics.as_deref().is_some_and(|s| !s.trim().is_empty())
        })
        .map(|r| {
            let has_sync = r.synced_lyrics.as_deref().is_some_and(|s| !s.trim().is_empty());
            let art_match = !wanted.is_empty()
                && r.artist_name
                    .as_deref()
                    .map(|a| {
                        let al = a.to_lowercase();
                        al.contains(&wanted) || wanted.contains(&al)
                    })
                    .unwrap_or(false);
            let dur_bonus = match (duration_secs, r.duration) {
                (Some(target), Some(cand)) if cand.is_finite() && cand > 0.0 => {
                    let diff = (cand.round() as u64).abs_diff(target);
                    if diff <= 3 {
                        3
                    } else if diff <= 10 {
                        1
                    } else {
                        0
                    }
                }
                _ => 0,
            };
            let score = (art_match as u8) * 4 + dur_bonus + (has_sync as u8) * 2;
            (score, r)
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0));
    scored.into_iter().next().map(|(_, r)| r)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_formats_lrc_roundtrip() {
        let lrc = "[00:12.50] Primera línea\n[00:18.00][01:02.25] Estribillo\n[ar:ABBA]";
        let cues = parse_lrc(lrc);
        assert_eq!(cues.len(), 3);
        let serialized = format_lrc(&cues);
        assert!(serialized.contains("[00:12.50] Primera línea"));
        assert!(serialized.contains("[01:02.25] Estribillo"));
    }
}
