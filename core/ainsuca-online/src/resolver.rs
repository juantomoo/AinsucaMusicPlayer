use crate::http::{OnlineError, Result};
use crate::musicmp3::{MusicMp3Category, fetch_musicmp3_catalog};
use crate::plugins::is_plugin_active;
use crate::soundcloud::{resolve_soundcloud_stream, search_soundcloud_tracks};
use crate::streaming::{AudiusGenre, StreamingItem, StreamingKind, fetch_audius_tracks, fetch_hearthis_tracks};
use crate::ytmusic::{resolve_ytdlp_stream, search_ytmusic};

fn norm(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn score_match(artist: &str, title: &str, duration_ms: Option<u64>, cand: &StreamingItem) -> i32 {
    if cand.kind != StreamingKind::Track || cand.stream_url.is_none() {
        return -1000;
    }
    let qa = norm(artist);
    let qt = norm(title);
    let ca = norm(&cand.artist);
    let ct = norm(&cand.title);
    let mut score = 0;
    if ct == qt {
        score += 50;
    } else if ct.contains(&qt) || qt.contains(&ct) {
        score += 25;
    }
    if !qa.is_empty() && (ca == qa || ca.contains(&qa) || qa.contains(&ca)) {
        score += 35;
    }
    if let (Some(d1), Some(d2)) = (duration_ms, cand.duration_ms) {
        let diff = d1.abs_diff(d2);
        if diff <= 3_500 {
            score += 25;
        } else if diff <= 12_000 {
            score += 10;
        } else if diff > 45_000 {
            score -= 20;
        }
    }
    score
}

/// Resuelve una canción de catálogo (ej. Deezer / MusicBrainz / Favoritas remotas)
/// hacia un stream reproducible real en cascada:
/// MusicMP3 ★ → SoundCloud → Audius → HearThis → YouTube Music (solo si el plugin `yt-dlp` está activo).
pub fn resolve_streaming_audio(
    artist: &str,
    title: &str,
    duration_ms: Option<u64>,
) -> Result<StreamingItem> {
    let q = format!("{} {}", artist.trim(), title.trim()).trim().to_string();
    if q.is_empty() {
        return Err(OnlineError::Empty);
    }

    // 1. MusicMP3 ★ (principal)
    if let Ok(items) = fetch_musicmp3_catalog(MusicMp3Category::Top, Some(&q), 8)
        && let Some(best) = items
            .into_iter()
            .filter(|i| i.kind == StreamingKind::Track && i.stream_url.is_some())
            .max_by_key(|c| score_match(artist, title, duration_ms, c))
        && score_match(artist, title, duration_ms, &best) >= 35
    {
        return Ok(best);
    }

    // 2. SoundCloud APIv2 (si plugin activo); guarda preview de 30s solo como último respaldo.
    let mut preview_fallback: Option<StreamingItem> = None;
    if is_plugin_active("soundcloud-ext")
        && let Ok(items) = search_soundcloud_tracks(&q, 6)
        && let Some(mut best) = items
            .into_iter()
            .max_by_key(|c| score_match(artist, title, duration_ms, c))
        && score_match(artist, title, duration_ms, &best) >= 35
    {
        if let Some(ref raw) = best.stream_url
            && raw.starts_with("sc-transcode:")
            && let Ok(resolved) = resolve_soundcloud_stream(raw)
        {
            best.stream_url = Some(resolved.clone());
            if resolved.contains("/preview/") || best.duration_ms.is_some_and(|d| d <= 35_000) {
                preview_fallback = Some(best);
            } else {
                return Ok(best);
            }
        }
    }

    // 3. Audius
    if let Ok(items) = fetch_audius_tracks(AudiusGenre::All, Some(&q), 6)
        && let Some(best) = items
            .into_iter()
            .max_by_key(|c| score_match(artist, title, duration_ms, c))
        && score_match(artist, title, duration_ms, &best) >= 35
    {
        return Ok(best);
    }

    // 4. HearThis.at
    if let Ok(items) = fetch_hearthis_tracks(Some(&q), 6)
        && let Some(best) = items
            .into_iter()
            .max_by_key(|c| score_match(artist, title, duration_ms, c))
        && score_match(artist, title, duration_ms, &best) >= 40
    {
        return Ok(best);
    }

    // 5. Plugin opcional YouTube Music (yt-dlp)
    if is_plugin_active("yt-dlp")
        && let Ok(items) = search_ytmusic(&q, 5)
        && let Some(mut best) = items
            .into_iter()
            .max_by_key(|c| score_match(artist, title, duration_ms, c))
        && score_match(artist, title, duration_ms, &best) >= 30
        && let Some(ref raw) = best.stream_url
        && let Ok(direct_url) = resolve_ytdlp_stream(raw)
    {
        best.stream_url = Some(direct_url);
        return Ok(best);
    }

    if let Some(fallback) = preview_fallback {
        return Ok(fallback);
    }
    Err(OnlineError::Empty)
}
