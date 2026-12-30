use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::http::{OnlineError, Result};
use crate::musicmp3::{fetch_musicmp3_album_tracks, fetch_musicmp3_catalog_full};
use crate::plugins::is_plugin_active;
use crate::soundcloud::{resolve_soundcloud_stream, search_soundcloud_tracks};
use crate::streaming::{
    AudiusGenre, StreamingItem, StreamingKind, fetch_audius_tracks, fetch_hearthis_tracks,
};
use crate::ytmusic::{resolve_ytdlp_stream, search_ytmusic};

static MUSICMP3_DOWN_UNTIL: AtomicU64 = AtomicU64::new(0);

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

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
    if !qt.is_empty() {
        if ct == qt {
            score += 55;
        } else if ct.contains(&qt) || qt.contains(&ct) {
            score += 28;
        }
    }
    if !qa.is_empty() {
        if ca == qa {
            score += 45;
        } else if ca.contains(&qa) || qa.contains(&ca) {
            score += 32;
        } else {
            // Solo puntuar palabras del artista contra el campo artista (evita falsos positivos en "(X cover)").
            let qa_words: Vec<&str> = qa.split_whitespace().filter(|w| w.len() >= 3).collect();
            let hits = qa_words.iter().filter(|w| ca.contains(*w)).count();
            if hits > 0 {
                score += (hits as i32 * 10).min(24);
            } else {
                score -= 25;
            }
        }
    }
    for bad in ["cover", "tribute", "karaoke"] {
        if ct.contains(bad) && !qt.contains(bad) {
            score -= 60;
        }
    }
    if let (Some(d1), Some(d2)) = (duration_ms, cand.duration_ms) {
        let diff = d1.abs_diff(d2);
        if diff <= 3_500 {
            score += 25;
        } else if diff <= 12_000 {
            score += 10;
        } else if diff > 45_000 {
            score -= 22;
        }
        // Penaliza fuertemente clips de ~30 s cuando la canción real es más larga.
        if d1 > 60_000 && d2 <= 35_000 {
            score -= 80;
        }
    }
    score
}

fn try_musicmp3_full(
    artist: &str,
    title: &str,
    duration_ms: Option<u64>,
    trace: &mut Vec<String>,
) -> Option<StreamingItem> {
    let clean_artist = artist.trim();
    let clean_title = title.trim();
    // Quitamos sufijos tipo "(Remastered)", "(feat. ...)" para un segundo intento si falla.
    let short_title = clean_title
        .split(['(', '['])
        .next()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(clean_title);

    let mut queries = Vec::new();
    let full_q = format!("{clean_artist} {clean_title}").trim().to_string();
    if !full_q.is_empty() {
        queries.push(full_q);
    }
    if short_title != clean_title {
        let sq = format!("{clean_artist} {short_title}").trim().to_string();
        if !queries.contains(&sq) {
            queries.push(sq);
        }
    }
    if !clean_title.is_empty() && !queries.contains(&clean_title.to_string()) {
        queries.push(clean_title.to_string());
    }

    let now = now_secs();
    if now < MUSICMP3_DOWN_UNTIL.load(Ordering::Relaxed) {
        trace.push("MusicMP3: omitido temporalmente tras timeout reciente".into());
        return None;
    }

    let mut best_album_cands: Vec<StreamingItem> = Vec::new();
    let mut weak_track: Option<(i32, StreamingItem)> = None;
    for q in &queries {
        match fetch_musicmp3_catalog_full(None, Some(q), 120) {
            Ok(items) => {
                MUSICMP3_DOWN_UNTIL.store(0, Ordering::Relaxed);
                let mut best_track: Option<(i32, StreamingItem)> = None;
                for it in items {
                    if it.kind == StreamingKind::Track && it.stream_url.is_some() {
                        let sc = score_match(clean_artist, short_title, duration_ms, &it)
                            .max(score_match(clean_artist, clean_title, duration_ms, &it));
                        if sc >= 30 && best_track.as_ref().is_none_or(|(b, _)| sc > *b) {
                            best_track = Some((sc, it));
                        }
                    } else if it.kind == StreamingKind::Album && best_album_cands.len() < 3 {
                        let na = norm(clean_artist);
                        let ia = norm(&it.artist);
                        if na.is_empty() || ia.contains(&na) || na.contains(&ia) {
                            best_album_cands.push(it);
                        }
                    }
                }
                if let Some((sc, hit)) = best_track {
                    if sc >= 60 {
                        trace.push(format!("MusicMP3: match exacto (score={sc}) para '{q}'"));
                        return Some(hit);
                    }
                    if weak_track.as_ref().is_none_or(|(b, _)| sc > *b) {
                        weak_track = Some((sc, hit));
                    }
                }
                trace.push(format!("MusicMP3: sin match exacto para '{q}'"));
            }
            Err(e) => {
                trace.push(format!("MusicMP3 error en '{q}': {e}"));
                // En caso de timeout o fallo de red, activamos cooldown de 60s y saltamos al respaldo.
                MUSICMP3_DOWN_UNTIL.store(now_secs() + 60, Ordering::Relaxed);
                return None;
            }
        }
    }

    // Respaldo dentro de álbumes coincidentes de MusicMP3 (evita caer en clips de 29s o covers).
    for alb in best_album_cands.into_iter().take(2) {
        match fetch_musicmp3_album_tracks(
            &alb.id,
            &alb.artist,
            &alb.title,
            alb.artwork_url.as_deref(),
        ) {
            Ok(tracks) => {
                if let Some((sc, hit)) = tracks
                    .into_iter()
                    .filter(|i| i.kind == StreamingKind::Track && i.stream_url.is_some())
                    .map(|c| {
                        let s = score_match(clean_artist, short_title, duration_ms, &c)
                            .max(score_match(clean_artist, clean_title, duration_ms, &c));
                        (s, c)
                    })
                    .max_by_key(|(s, _)| *s)
                    && sc >= 30
                {
                    trace.push(format!(
                        "MusicMP3 álbum '{}': match encontrado (score={sc})",
                        alb.title
                    ));
                    return Some(hit);
                }
            }
            Err(e) => trace.push(format!("MusicMP3 álbum '{}' error: {e}", alb.title)),
        }
    }
    if let Some((sc, hit)) = weak_track {
        trace.push(format!("MusicMP3: respaldo parcial (score={sc})"));
        return Some(hit);
    }
    None
}

/// Resuelve una canción de catálogo global hacia un stream completo real en cascada:
/// MusicMP3 ★ (búsqueda directa + título limpio + álbumes) → Audio comunitario (rechazando clips 30s)
/// → Audius → HearThis → Extractor externo (solo si el plugin `yt-dlp` está activo).
/// Devuelve también una traza legible para depuración y reporte de errores.
pub fn resolve_streaming_audio_with_trace(
    artist: &str,
    title: &str,
    duration_ms: Option<u64>,
) -> (Result<StreamingItem>, Vec<String>) {
    let mut trace = Vec::new();
    let q = format!("{} {}", artist.trim(), title.trim()).trim().to_string();
    if q.is_empty() {
        trace.push("consulta vacía".into());
        return (Err(OnlineError::Empty), trace);
    }

    // 1. MusicMP3 ★ (principal — evita clips de 29/30s)
    if let Some(hit) = try_musicmp3_full(artist, title, duration_ms, &mut trace) {
        return (Ok(hit), trace);
    }

    // 2. Audio comunitario API (si plugin activo); nunca usa preview de 30s salvo último recurso explícito.
    let mut preview_fallback: Option<StreamingItem> = None;
    if is_plugin_active("soundcloud-ext") {
        match search_soundcloud_tracks(&q, 8) {
            Ok(items) => {
                let ranked: Vec<(i32, StreamingItem)> = items
                    .into_iter()
                    .map(|c| (score_match(artist, title, duration_ms, &c), c))
                    .filter(|(s, _)| *s >= 30)
                    .collect();
                for (sc, mut cand) in ranked {
                    if let Some(ref raw) = cand.stream_url
                        && raw.starts_with("sc-transcode:")
                        && let Ok(resolved) = resolve_soundcloud_stream(raw)
                    {
                        let is_preview = resolved.contains("/preview/")
                            || (duration_ms.is_none_or(|d| d > 60_000)
                                && cand.duration_ms.is_some_and(|d| d <= 35_000));
                        cand.stream_url = Some(resolved);
                        if is_preview {
                            trace.push(format!("API comunitaria devolvió solo vista previa ~30s (score={sc})"));
                            cand.meta = "Vista previa (~30s)".into();
                            if preview_fallback.is_none() {
                                preview_fallback = Some(cand);
                            }
                        } else {
                            trace.push(format!("API comunitaria: audio completo (score={sc})"));
                            return (Ok(cand), trace);
                        }
                    }
                }
            }
            Err(e) => trace.push(format!("API comunitaria error: {e}")),
        }
    }

    // 3. Audius
    match fetch_audius_tracks(AudiusGenre::All, Some(&q), 8) {
        Ok(items) => {
            if let Some((sc, best)) = items
                .into_iter()
                .map(|c| (score_match(artist, title, duration_ms, &c), c))
                .max_by_key(|(s, _)| *s)
                && sc >= 35
            {
                trace.push(format!("Audius: audio encontrado (score={sc})"));
                return (Ok(best), trace);
            }
            trace.push("Audius: sin coincidencia suficiente".into());
        }
        Err(e) => trace.push(format!("Audius error: {e}")),
    }

    // 4. HearThis.at
    match fetch_hearthis_tracks(Some(&q), 6) {
        Ok(items) => {
            if let Some((sc, best)) = items
                .into_iter()
                .map(|c| (score_match(artist, title, duration_ms, &c), c))
                .max_by_key(|(s, _)| *s)
                && sc >= 40
            {
                trace.push(format!("HearThis: audio encontrado (score={sc})"));
                return (Ok(best), trace);
            }
            trace.push("HearThis: sin coincidencia suficiente".into());
        }
        Err(e) => trace.push(format!("HearThis error: {e}")),
    }

    // 5. Plugin opcional externo (yt-dlp)
    if is_plugin_active("yt-dlp") {
        match search_ytmusic(&q, 5) {
            Ok(items) => {
                if let Some((sc, mut best)) = items
                    .into_iter()
                    .map(|c| (score_match(artist, title, duration_ms, &c), c))
                    .max_by_key(|(s, _)| *s)
                    && sc >= 30
                    && let Some(ref raw) = best.stream_url
                    && let Ok(direct_url) = resolve_ytdlp_stream(raw)
                {
                    best.stream_url = Some(direct_url);
                    trace.push(format!("Extractor yt-dlp: audio encontrado (score={sc})"));
                    return (Ok(best), trace);
                }
                trace.push("Extractor yt-dlp: sin coincidencia suficiente".into());
            }
            Err(e) => trace.push(format!("Extractor yt-dlp error: {e}")),
        }
    }

    if let Some(fallback) = preview_fallback {
        trace.push("Usando vista previa ~30s como último respaldo disponible".into());
        return (Ok(fallback), trace);
    }
    (
        Err(OnlineError::Http(format!(
            "sin fuente de audio completa ({})",
            trace.join(" | ")
        ))),
        trace,
    )
}

pub fn resolve_streaming_audio(
    artist: &str,
    title: &str,
    duration_ms: Option<u64>,
) -> Result<StreamingItem> {
    resolve_streaming_audio_with_trace(artist, title, duration_ms).0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk(artist: &str, title: &str, dur_ms: Option<u64>) -> StreamingItem {
        StreamingItem {
            id: "x".into(),
            source: "MusicMP3".into(),
            kind: StreamingKind::Track,
            title: title.into(),
            artist: artist.into(),
            meta: String::new(),
            duration_ms: dur_ms,
            artwork_url: None,
            stream_url: Some("https://listen.musicmp3.ru/abc".into()),
            referer: None,
            user_agent: None,
        }
    }

    #[test]
    fn prefers_original_artist_over_cover_and_rejects_30s_preview() {
        let cover = mk("SOM", "Enjoy The Silence (Depeche Mode cover)", Some(252_000));
        let orig = mk("Depeche Mode", "Enjoy The Silence", Some(252_000));
        let preview = mk("Depeche Mode", "Enjoy The Silence", Some(29_000));
        assert!(
            score_match("Depeche Mode", "Enjoy the Silence", Some(252_000), &orig)
                > score_match("Depeche Mode", "Enjoy the Silence", Some(252_000), &cover)
        );
        assert!(score_match("Depeche Mode", "Enjoy the Silence", Some(252_000), &cover) < 30);
        assert!(
            score_match("Depeche Mode", "Enjoy the Silence", Some(252_000), &orig)
                > score_match("Depeche Mode", "Enjoy the Silence", Some(252_000), &preview)
        );
    }
}
