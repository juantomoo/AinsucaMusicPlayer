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
    pub cues: Vec<LyricCue>,
    pub plain_lines: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct LrcLibRecord {
    #[serde(rename = "trackName")]
    track_name: Option<String>,
    #[serde(rename = "artistName")]
    artist_name: Option<String>,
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

fn parse_lrc_timestamp(tag: &str) -> Option<u64> {
    let (mins_s, secs_s) = tag.split_once(':')?;
    let mins: u64 = mins_s.trim().parse().ok()?;
    let secs: f64 = secs_s.trim().parse().ok()?;
    if !secs.is_finite() || secs < 0.0 {
        return None;
    }
    Some(mins * 60_000 + (secs * 1000.0).round() as u64)
}

fn clean_term(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut depth = 0usize;
    for ch in s.chars() {
        match ch {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            _ if depth == 0 => out.push(ch),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn record_to_result(rec: LrcLibRecord) -> LyricsResult {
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
        cues,
        plain_lines,
    }
}

/// Busca letras sincronizadas en LRCLIB siguiendo la estrategia en cascada de EclipseTV.
pub fn fetch_lrclib_lyrics(title: &str, artist: &str) -> Result<LyricsResult> {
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
            && let Some(best) = pick_best(list)
        {
            return Ok(record_to_result(best));
        }

        let search_q = format!(
            "https://lrclib.net/api/search?q={}",
            url_encode(&format!("{clean_artist} {clean_title}"))
        );
        if let Ok(list) = get_json::<Vec<LrcLibRecord>>(&search_q)
            && let Some(best) = pick_best(list)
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
            && let Some(best) = pick_best(list)
        {
            return Ok(record_to_result(best));
        }
    }

    Ok(LyricsResult::default())
}

fn pick_best(list: Vec<LrcLibRecord>) -> Option<LrcLibRecord> {
    let mut plain_candidate = None;
    for rec in list {
        if rec
            .synced_lyrics
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty())
        {
            return Some(rec);
        }
        if plain_candidate.is_none()
            && rec
                .plain_lyrics
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty())
        {
            plain_candidate = Some(rec);
        }
    }
    plain_candidate
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_synced_lrc_lines() {
        let lrc = "[00:12.50] Primera línea\n[00:18.00][01:02.25] Estribillo\n[ar:ABBA]";
        let cues = parse_lrc(lrc);
        assert_eq!(cues.len(), 3);
        assert_eq!(cues[0].time_ms, 12_500);
        assert_eq!(cues[0].text, "Primera línea");
        assert_eq!(cues[1].time_ms, 18_000);
        assert_eq!(cues[2].time_ms, 62_250);
    }
}
