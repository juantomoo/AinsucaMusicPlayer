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

fn strip_parens(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut depth = 0usize;
    for c in s.chars() {
        match c {
            '(' | '[' | '{' => {
                depth += 1;
                out.push(' ');
            }
            ')' | ']' | '}' => {
                depth = depth.saturating_sub(1);
                out.push(' ');
            }
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out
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

fn core_title(s: &str) -> String {
    const VERSION_WORDS: &[&str] = &[
        "live",
        "remastered",
        "remaster",
        "version",
        "edit",
        "radio",
        "mix",
        "mono",
        "stereo",
        "deluxe",
        "bonus",
        "demo",
        "acoustic",
        "instrumental",
        "session",
        "sessions",
        "original",
        "album",
        "single",
        "explicit",
        "clean",
        "hd",
        "hq",
        "official",
        "audio",
        "video",
        "lyric",
        "lyrics",
        "feat",
        "ft",
    ];
    let n = norm(&strip_parens(s));
    let all_toks: Vec<&str> = n.split_whitespace().collect();
    let kept: Vec<&str> = all_toks
        .iter()
        .copied()
        .filter(|w| !VERSION_WORDS.contains(w) && !(w.len() == 4 && w.bytes().all(|b| b.is_ascii_digit())))
        .collect();
    if kept.is_empty() {
        all_toks.join(" ")
    } else {
        kept.join(" ")
    }
}

fn split_dash_head(s: &str) -> &str {
    for sep in [" - ", " — ", " – ", " | "] {
        if let Some((head, _)) = s.split_once(sep)
            && !head.trim().is_empty()
        {
            return head.trim();
        }
    }
    s
}

fn split_dash_tail<'a>(s: &'a str) -> Option<&'a str> {
    for sep in [" - ", " — ", " – "] {
        if let Some((_, tail)) = s.split_once(sep)
            && !tail.trim().is_empty()
        {
            return Some(tail.trim());
        }
    }
    None
}

fn contains_word_bounded(hay: &str, needle: &str) -> bool {
    if hay.is_empty() || needle.is_empty() {
        return false;
    }
    let h = format!(" {hay} ");
    let n = format!(" {needle} ");
    h.contains(&n)
}

fn sig_artist_tokens(s: &str) -> Vec<&str> {
    const STOP: &[&str] = &["the", "and", "los", "las", "del", "de", "la", "el", "y", "feat", "ft", "with"];
    s.split_whitespace()
        .filter(|w| w.len() >= 2 && !STOP.contains(w))
        .collect()
}

fn artist_match_score(qa: &str, ca: &str) -> Option<i32> {
    if qa.is_empty() {
        return Some(0);
    }
    if ca.is_empty() {
        return None;
    }
    if ca == qa {
        return Some(45);
    }
    if qa.len() >= 3 && contains_word_bounded(ca, qa) {
        return Some(34);
    }
    if ca.len() >= 3 && contains_word_bounded(qa, ca) {
        return Some(34);
    }
    let qt = sig_artist_tokens(qa);
    let ct: Vec<&str> = ca.split_whitespace().collect();
    if qt.is_empty() {
        return None;
    }
    let hits = qt.iter().filter(|w| ct.contains(*w)).count();
    if hits == qt.len() || (hits >= 2 && hits * 5 >= qt.len() * 3) {
        return Some(26);
    }
    None
}

fn title_match_score(qt_raw: &str, qt_core: &str, ct_cands: &[String]) -> Option<i32> {
    if qt_core.is_empty() {
        return Some(0);
    }
    let mut best: Option<i32> = None;
    for ct in ct_cands {
        if ct.is_empty() {
            continue;
        }
        let s = if *ct == qt_raw || *ct == qt_core {
            Some(55)
        } else if qt_core.len() >= 4
            && (contains_word_bounded(ct, qt_core) || contains_word_bounded(qt_core, ct))
        {
            let q_toks: Vec<&str> = qt_core.split_whitespace().collect();
            let c_toks: Vec<&str> = ct.split_whitespace().collect();
            let max_len = q_toks.len().max(c_toks.len()).max(1);
            let min_len = q_toks.len().min(c_toks.len());
            if min_len * 100 >= max_len * 55 {
                Some(38)
            } else {
                None
            }
        } else {
            None
        };
        if let Some(sc) = s {
            best = Some(best.map_or(sc, |b| b.max(sc)));
        }
    }
    best
}

fn score_match(artist: &str, title: &str, duration_ms: Option<u64>, cand: &StreamingItem) -> i32 {
    if cand.kind != StreamingKind::Track || cand.stream_url.is_none() {
        return -1000;
    }
    let qa = norm(artist);
    let qt_raw = norm(title);
    let qt_core = core_title(title);
    let ca = norm(&cand.artist);
    let ct_raw = norm(&cand.title);
    let is_structured_catalog = cand.source.eq_ignore_ascii_case("MusicMP3");

    // 1. Puerta estricta de artista:
    //    - En catálogo estructurado (MusicMP3) SOLO se valida contra cand.artist (evita "(X cover)").
    //    - En fuentes comunitarias se permite también prefijo "Artista - Título" al inicio del título.
    let mut artist_in_title = false;
    let artist_sc = if let Some(sc) = artist_match_score(&qa, &ca) {
        sc
    } else if !is_structured_catalog && !qa.is_empty() && contains_word_bounded(
        split_dash_head(&cand.title).to_lowercase().as_str().trim(),
        artist.to_lowercase().trim(),
    ) && ct_raw.starts_with(&format!("{qa} "))
    {
        artist_in_title = true;
        30
    } else {
        return -1000;
    };

    // 2. Puerta estricta de título principal (exacto o contención con alta cobertura de tokens).
    let mut title_cands = vec![ct_raw.clone(), core_title(&cand.title)];
    let dash_head = split_dash_head(&cand.title);
    if dash_head != cand.title {
        title_cands.push(core_title(dash_head));
    }
    if artist_in_title
        && let Some(tail) = split_dash_tail(&cand.title)
    {
        title_cands.push(core_title(tail));
    }
    if artist_in_title
        && let Some(rest) = ct_raw.strip_prefix(&format!("{qa} "))
    {
        title_cands.push(core_title(rest));
    }
    let Some(title_sc) = title_match_score(&qt_raw, &qt_core, &title_cands) else {
        return -1000;
    };

    let mut score = artist_sc + title_sc;

    // 3. Rechaza covers, tributos y karaokes cuando la consulta no los pide.
    for bad in ["cover", "tribute", "karaoke", "parody", "ringtone", "8 bit", "8bit", "lullaby"] {
        if contains_word_bounded(&ct_raw, bad) && !contains_word_bounded(&qt_raw, bad) {
            return -1000;
        }
    }

    // 4. Ajuste de coincidencia en vivo vs estudio.
    let q_live = contains_word_bounded(&qt_raw, "live");
    let c_live = contains_word_bounded(&ct_raw, "live");
    if q_live && c_live {
        score += 8;
    } else if !q_live && c_live {
        score -= 8;
    }

    // 5. Ajuste por duración y rechazo fuerte de clips de vista previa (~30s).
    if let (Some(d1), Some(d2)) = (duration_ms, cand.duration_ms) {
        let diff = d1.abs_diff(d2);
        if diff <= 3_500 {
            score += 25;
        } else if diff <= 12_000 {
            score += 10;
        } else if diff > 45_000 {
            score -= 22;
        }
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
    for q in &queries {
        match fetch_musicmp3_catalog_full(None, Some(q), 120) {
            Ok(items) => {
                MUSICMP3_DOWN_UNTIL.store(0, Ordering::Relaxed);
                let mut best_track: Option<(i32, StreamingItem)> = None;
                for it in items {
                    if it.kind == StreamingKind::Track && it.stream_url.is_some() {
                        let sc = score_match(clean_artist, short_title, duration_ms, &it)
                            .max(score_match(clean_artist, clean_title, duration_ms, &it));
                        if sc >= 65 && best_track.as_ref().is_none_or(|(b, _)| sc > *b) {
                            best_track = Some((sc, it));
                        }
                    } else if it.kind == StreamingKind::Album && best_album_cands.len() < 3 {
                        let na = norm(clean_artist);
                        let ia = norm(&it.artist);
                        if na.is_empty() || artist_match_score(&na, &ia).is_some() {
                            best_album_cands.push(it);
                        }
                    }
                }
                if let Some((sc, hit)) = best_track {
                    trace.push(format!("MusicMP3: match exacto (score={sc}) para '{q}'"));
                    return Some(hit);
                }
                trace.push(format!("MusicMP3: sin match verificado para '{q}'"));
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
                    && sc >= 65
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
                    .filter(|(s, _)| *s >= 60)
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
                && sc >= 60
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
                && sc >= 60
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
                    && sc >= 60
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

    fn mk_src(source: &str, artist: &str, title: &str, dur_ms: Option<u64>) -> StreamingItem {
        StreamingItem {
            id: "x".into(),
            source: source.into(),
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
        assert!(score_match("Depeche Mode", "Enjoy the Silence", Some(252_000), &cover) < 0);
        assert!(
            score_match("Depeche Mode", "Enjoy the Silence", Some(252_000), &orig)
                > score_match("Depeche Mode", "Enjoy the Silence", Some(252_000), &preview)
        );
        assert!(score_match("Depeche Mode", "Enjoy the Silence", Some(252_000), &preview) < 65);
    }

    #[test]
    fn rejects_wrong_artist_and_wrong_title_false_positives() {
        // Caso real reportado: Airbag — Redemption (Live) NO debe coincidir con Gackt — REDEMPTION (Live).
        let airbag = mk("Airbag", "Redemption (Live)", Some(244_000));
        assert!(score_match("Gackt", "REDEMPTION (Live)", Some(244_000), &airbag) < 0);

        // Caso real reportado: 𝄞 — GACKT - U+K NO debe coincidir con Gackt — RETURNER (Live).
        let gackt_uk = mk_src(
            "Comunidad",
            "𝄞",
            "GACKT - U+K (LIVE Requiem et Reminiscence 2001)",
            Some(284_000),
        );
        assert!(score_match("Gackt", "RETURNER (Live)", Some(284_000), &gackt_uk) < 0);

        // Caso real válido: subida comunitaria con "Artista - Título" coincidente sí pasa.
        let gackt_ret = mk_src(
            "Comunidad",
            "archive_user",
            "GACKT - RETURNER (Live)",
            Some(284_000),
        );
        assert!(score_match("Gackt", "RETURNER (Live)", Some(284_000), &gackt_ret) >= 60);

        // Caso real válido: This Mortal Coil — Song To The Siren - Elizabeth Fraser & Robin Guthrie.
        let tmc = mk(
            "This Mortal Coil",
            "Song To The Siren - Elizabeth Fraser & Robin Guthrie",
            None,
        );
        assert!(
            score_match("This Mortal Coil", "Song To The Siren (Remastered)", Some(210_000), &tmc)
                >= 90
        );
    }
}
