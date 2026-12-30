use std::collections::{HashMap, HashSet};
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::db::make_track_uid;
use crate::duplicates::normalize_key_part;
use crate::model::{PlaybackEvent, Track, TrackReaction};
use crate::moodbar::Moodbar;
use crate::playlists::SuggestedPlaylist;

const HALF_LIFE_SECS: f64 = 90.0 * 86_400.0;

pub fn event_weight(event_type: &str) -> f64 {
    match event_type {
        "favorite" => 4.0,
        "like" | "download" => 2.0,
        "play_complete" | "playlist_add" => 1.5,
        "repeat" => 1.0,
        "early_skip" => -0.8,
        "dislike" => -6.0,
        _ => 0.0,
    }
}

pub fn current_unix_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Aproxima la franja horaria local sin depender de crates pesados:
/// 0 = madrugada (0-5), 1 = mañana (6-11), 2 = tarde (12-17), 3 = noche (18-23).
pub fn hour_bucket_from_unix(unix_secs: i64, utc_offset_hours: i32) -> i32 {
    let shifted = unix_secs + (utc_offset_hours as i64) * 3600;
    let hour = shifted.rem_euclid(86_400) / 3600;
    match hour {
        0..=5 => 0,
        6..=11 => 1,
        12..=17 => 2,
        _ => 3,
    }
}

pub fn hour_bucket_label(bucket: i32) -> &'static str {
    match bucket {
        0 => "Madrugada",
        1 => "Mañana",
        2 => "Tarde",
        _ => "Noche",
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct MoodFeatures {
    pub luminance: f32,
    pub saturation: f32,
    pub warmth: f32,
    pub dynamics: f32,
}

impl MoodFeatures {
    pub fn from_moodbar(mood: &Moodbar) -> Self {
        let n = mood.samples.len().max(1) as f32;
        let (mut sum_l, mut sum_s, mut sum_w) = (0.0_f32, 0.0_f32, 0.0_f32);
        let mut lums = Vec::with_capacity(mood.samples.len());
        for &[r, g, b] in &mood.samples {
            let rf = r as f32 / 255.0;
            let gf = g as f32 / 255.0;
            let bf = b as f32 / 255.0;
            let lum = 0.299 * rf + 0.587 * gf + 0.114 * bf;
            let mx = rf.max(gf).max(bf);
            let mn = rf.min(gf).min(bf);
            let sat = if mx > 0.001 { (mx - mn) / mx } else { 0.0 };
            let warm = rf - bf;
            sum_l += lum;
            sum_s += sat;
            sum_w += warm;
            lums.push(lum);
        }
        let mean_l = sum_l / n;
        let var_l = lums.iter().map(|l| (l - mean_l) * (l - mean_l)).sum::<f32>() / n;
        Self {
            luminance: mean_l,
            saturation: sum_s / n,
            warmth: sum_w / n,
            dynamics: var_l.sqrt(),
        }
    }

    pub fn mood_label(self) -> &'static str {
        if self.luminance < 0.39 {
            "Nocturno"
        } else if self.luminance >= 0.60 && self.saturation >= 0.35 {
            "Energía luminosa"
        } else if self.warmth >= 0.14 && self.luminance < 0.56 {
            "Cálido / Melancólico"
        } else if self.dynamics < 0.12 {
            "Foco / Ambient"
        } else {
            "Equilibrado"
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AffinityEntry {
    pub label: String,
    pub score: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TasteProfile {
    pub favorite_count: usize,
    pub liked_count: usize,
    pub disliked_count: usize,
    pub total_events: usize,
    pub top_artists: Vec<AffinityEntry>,
    pub top_genres: Vec<AffinityEntry>,
    pub top_decades: Vec<AffinityEntry>,
    pub artist_weights: HashMap<String, f64>,
    pub genre_weights: HashMap<String, f64>,
    pub decade_weights: HashMap<i32, f64>,
    pub hour_genre_weights: HashMap<(i32, String), f64>,
    pub favorite_uids: HashSet<String>,
    pub liked_uids: HashSet<String>,
    pub disliked_uids: HashSet<String>,
}

fn decay_factor(now_secs: i64, event_ts: i64) -> f64 {
    let age = (now_secs - event_ts).max(0) as f64;
    0.5_f64.powf(age / HALF_LIFE_SECS)
}

fn clean_primary_genre(raw: &str) -> Option<String> {
    let g = raw.split([';', '/', ',']).next().unwrap_or(raw).trim();
    if g.len() < 3 || g.eq_ignore_ascii_case("other") || g.eq_ignore_ascii_case("unknown") {
        None
    } else {
        Some(g.to_string())
    }
}

fn top_entries(map: &HashMap<String, f64>, labels: &HashMap<String, String>, limit: usize) -> Vec<AffinityEntry> {
    let mut rows: Vec<AffinityEntry> = map
        .iter()
        .filter(|(_, v)| **v > 0.05)
        .map(|(k, v)| AffinityEntry {
            label: labels.get(k).cloned().unwrap_or_else(|| k.clone()),
            score: (*v * 100.0).round() / 100.0,
        })
        .collect();
    rows.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.label.cmp(&b.label))
    });
    rows.truncate(limit);
    rows
}

pub fn build_taste_profile(
    reactions: &[TrackReaction],
    events: &[PlaybackEvent],
    now_secs: i64,
) -> TasteProfile {
    let mut p = TasteProfile::default();
    let mut artist_labels = HashMap::new();
    let mut genre_labels = HashMap::new();

    for r in reactions {
        if r.is_favorite {
            p.favorite_uids.insert(r.track_uid.clone());
        }
        if r.vote > 0 {
            p.liked_uids.insert(r.track_uid.clone());
        } else if r.vote < 0 {
            p.disliked_uids.insert(r.track_uid.clone());
        }

        let w = if r.is_favorite {
            4.0
        } else if r.vote > 0 {
            2.0
        } else if r.vote < 0 {
            -4.5
        } else {
            0.0
        };
        if w == 0.0 {
            continue;
        }
        let d = decay_factor(now_secs, r.updated_at);
        let eff = w * d;

        let ak = normalize_key_part(&r.artist);
        if !ak.is_empty() {
            artist_labels.entry(ak.clone()).or_insert_with(|| r.artist.clone());
            *p.artist_weights.entry(ak).or_insert(0.0) += eff;
        }
        if let Some(ref g_raw) = r.genre
            && let Some(g) = clean_primary_genre(g_raw)
        {
            let gk = normalize_key_part(&g);
            if !gk.is_empty() {
                genre_labels.entry(gk.clone()).or_insert(g);
                *p.genre_weights.entry(gk).or_insert(0.0) += eff;
            }
        }
        if let Some(y) = r.year
            && (1950..=2035).contains(&y)
        {
            *p.decade_weights.entry((y / 10) * 10).or_insert(0.0) += eff * 0.5;
        }
    }

    p.total_events = events.len();
    for ev in events {
        let d = decay_factor(now_secs, ev.ts);
        let eff = ev.weight * d;
        if eff.abs() < 0.001 {
            continue;
        }
        let ak = normalize_key_part(&ev.artist);
        if !ak.is_empty() {
            artist_labels.entry(ak.clone()).or_insert_with(|| ev.artist.clone());
            *p.artist_weights.entry(ak).or_insert(0.0) += eff * 0.7;
        }
        if let Some(ref g_raw) = ev.genre
            && let Some(g) = clean_primary_genre(g_raw)
        {
            let gk = normalize_key_part(&g);
            if !gk.is_empty() {
                genre_labels.entry(gk.clone()).or_insert(g);
                *p.genre_weights.entry(gk.clone()).or_insert(0.0) += eff * 0.8;
                *p.hour_genre_weights.entry((ev.hour_bucket, gk)).or_insert(0.0) += eff;
            }
        }
        if let Some(y) = ev.year
            && (1950..=2035).contains(&y)
        {
            *p.decade_weights.entry((y / 10) * 10).or_insert(0.0) += eff * 0.4;
        }
    }

    p.favorite_count = p.favorite_uids.len();
    p.liked_count = p.liked_uids.len();
    p.disliked_count = p.disliked_uids.len();
    p.top_artists = top_entries(&p.artist_weights, &artist_labels, 10);
    p.top_genres = top_entries(&p.genre_weights, &genre_labels, 8);
    let dec_map: HashMap<String, f64> = p
        .decade_weights
        .iter()
        .map(|(d, v)| (format!("{d}s"), *v))
        .collect();
    let dec_labels: HashMap<String, String> = dec_map.keys().map(|k| (k.clone(), k.clone())).collect();
    p.top_decades = top_entries(&dec_map, &dec_labels, 5);
    p
}

pub fn track_uid_for_track(t: &Track) -> String {
    make_track_uid(&t.artist, &t.title, "local", &t.path)
}

pub fn is_track_disliked(t: &Track, profile: &TasteProfile) -> bool {
    t.rating < 0 || profile.disliked_uids.contains(&track_uid_for_track(t))
}

/// Puntúa una pista según el perfil propio de gustos y la franja horaria.
/// Devuelve `None` si la pista está en **No me gusta** y `party_mode` está desactivado.
pub fn score_track(
    t: &Track,
    profile: &TasteProfile,
    hour_bucket: i32,
    party_mode: bool,
) -> Option<f64> {
    let uid = track_uid_for_track(t);
    let disliked = t.rating < 0 || profile.disliked_uids.contains(&uid);
    if disliked && !party_mode {
        return None;
    }

    let mut score = (t.play_count.min(40) as f64) * 0.15;
    if profile.favorite_uids.contains(&uid) || t.rating >= 2 {
        score += 5.0;
    } else if profile.liked_uids.contains(&uid) || t.rating == 1 {
        score += 2.5;
    } else if disliked {
        // En modo fiesta las pistas de "No me gusta" siguen disponibles para invitados.
        score += 0.2;
    }

    let ak = normalize_key_part(&t.artist);
    if let Some(&aw) = profile.artist_weights.get(&ak) {
        score += aw.clamp(-4.0, 8.0) * 0.55;
    }
    if let Some(ref g_raw) = t.genre
        && let Some(g) = clean_primary_genre(g_raw)
    {
        let gk = normalize_key_part(&g);
        if let Some(&gw) = profile.genre_weights.get(&gk) {
            score += gw.clamp(-3.0, 8.0) * 0.45;
        }
        if let Some(&hw) = profile.hour_genre_weights.get(&(hour_bucket, gk)) {
            score += hw.clamp(-2.0, 6.0) * 0.65;
        }
    }
    if let Some(y) = t.year
        && let Some(&dw) = profile.decade_weights.get(&((y / 10) * 10))
    {
        score += dw.clamp(-2.0, 6.0) * 0.35;
    }
    if matches!(t.format.as_str(), "flac" | "wav" | "alac" | "aiff" | "wv") {
        score += 0.35;
    }
    Some(score)
}

fn pick_diverse_scored(scored: Vec<(f64, Track)>, max_per_artist: usize, limit: usize) -> Vec<Track> {
    let mut artist_counts: HashMap<String, usize> = HashMap::new();
    let mut out = Vec::new();
    for (_, t) in scored {
        let k = normalize_key_part(&t.artist);
        let c = artist_counts.entry(k).or_insert(0);
        if *c < max_per_artist {
            *c += 1;
            out.push(t);
            if out.len() >= limit {
                break;
            }
        }
    }
    out
}

/// Genera playlists y mixes dinámicos usando reacciones, eventos, Moodbar y ReplayGain.
/// Excluye las canciones de **No me gusta** salvo cuando `party_mode` está activo.
pub fn suggest_smart_mixes(
    tracks: &[Track],
    reactions: &[TrackReaction],
    events: &[PlaybackEvent],
    now_secs: i64,
    hour_bucket: i32,
    party_mode: bool,
) -> Vec<SuggestedPlaylist> {
    let profile = build_taste_profile(reactions, events, now_secs);
    let mut out = Vec::new();

    // 1. Favoritas (locales)
    let favs: Vec<Track> = tracks
        .iter()
        .filter(|t| t.rating >= 2 || profile.favorite_uids.contains(&track_uid_for_track(t)))
        .cloned()
        .collect();
    if !favs.is_empty() {
        out.push(SuggestedPlaylist {
            name: "Favoritas".into(),
            reason: format!("{} canciones marcadas como favoritas", favs.len()),
            tracks: favs,
        });
    }

    // 2. Me gustan (excluyendo disliked)
    let liked: Vec<Track> = tracks
        .iter()
        .filter(|t| {
            !is_track_disliked(t, &profile)
                && (t.rating > 0 || profile.liked_uids.contains(&track_uid_for_track(t)))
        })
        .cloned()
        .collect();
    if !liked.is_empty() {
        out.push(SuggestedPlaylist {
            name: "Me gustan".into(),
            reason: format!("{} canciones con voto positivo", liked.len()),
            tracks: liked,
        });
    }

    // 3. Tu Mix de ahora (sensible a la franja horaria + gustos)
    let mut scored: Vec<(f64, Track)> = tracks
        .iter()
        .filter_map(|t| score_track(t, &profile, hour_bucket, party_mode).map(|s| (s, t.clone())))
        .collect();
    scored.sort_by(|a, b| {
        b.0.partial_cmp(&a.0)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.1.artist.cmp(&b.1.artist))
    });
    if scored.len() >= 4 {
        let mix = pick_diverse_scored(scored.clone(), 2, 30);
        out.push(SuggestedPlaylist {
            name: format!("Tu Mix · {}", hour_bucket_label(hour_bucket)),
            reason: if party_mode {
                "Modo fiesta activo (incluye canciones disponibles para invitados)".into()
            } else {
                "Afinado con tus gustos, franja horaria y sin «No me gusta»".into()
            },
            tracks: mix,
        });
    }

    // 4. Descubrir en tu biblioteca (sin reproducir, excluyendo disliked)
    let mut unheard: Vec<(f64, Track)> = scored
        .iter()
        .filter(|(_, t)| t.play_count == 0)
        .cloned()
        .collect();
    if unheard.len() >= 5 {
        unheard.sort_by(|a, b| {
            b.0.partial_cmp(&a.0)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.1.id.cmp(&b.1.id))
        });
        let picked = pick_diverse_scored(unheard, 1, 24);
        out.push(SuggestedPlaylist {
            name: "Redescubrir afines".into(),
            reason: "Canciones sin reproducir ordenadas por tu perfil".into(),
            tracks: picked,
        });
    }

    // 5. Moods automáticos vía Moodbar + ReplayGain (excluyendo disliked si !party_mode)
    let mut nocturnal = Vec::new();
    let mut energy = Vec::new();
    let mut focus = Vec::new();
    let mut warm = Vec::new();
    let mut seen_mood_artist = HashSet::new();
    for (_, t) in scored.iter().take(260) {
        let Some(ref mp) = t.mood_path else { continue };
        if !seen_mood_artist.insert(normalize_key_part(&t.artist)) {
            continue;
        }
        if let Ok(mood) = Moodbar::from_path(Path::new(mp)) {
            let feat = MoodFeatures::from_moodbar(&mood);
            match feat.mood_label() {
                "Nocturno" if nocturnal.len() < 20 => nocturnal.push(t.clone()),
                "Energía luminosa" if energy.len() < 20 => energy.push(t.clone()),
                "Cálido / Melancólico" if warm.len() < 20 => warm.push(t.clone()),
                "Foco / Ambient" if focus.len() < 20 => focus.push(t.clone()),
                _ => {}
            }
        }
    }
    if nocturnal.len() >= 4 {
        out.push(SuggestedPlaylist {
            name: "Mood · Nocturno".into(),
            reason: "Espectro oscuro y afinado a tus gustos".into(),
            tracks: nocturnal,
        });
    }
    if energy.len() >= 4 {
        out.push(SuggestedPlaylist {
            name: "Mood · Energía".into(),
            reason: "Alta luminancia y saturación espectral (Moodbar)".into(),
            tracks: energy,
        });
    }
    if warm.len() >= 4 {
        out.push(SuggestedPlaylist {
            name: "Mood · Cálido".into(),
            reason: "Dominancia armónica cálida (Moodbar)".into(),
            tracks: warm,
        });
    }
    if focus.len() >= 4 {
        out.push(SuggestedPlaylist {
            name: "Mood · Foco".into(),
            reason: "Baja varianza dinámica para concentración".into(),
            tracks: focus,
        });
    }

    // 6. Lista de referencia de No me gusta (si existe, para gestión manual/modo fiesta)
    let disliked: Vec<Track> = tracks
        .iter()
        .filter(|t| is_track_disliked(t, &profile))
        .cloned()
        .collect();
    if !disliked.is_empty() {
        out.push(SuggestedPlaylist {
            name: "No me gusta (disponibles para fiesta)".into(),
            reason: format!(
                "{} canciones excluidas de mixes automáticos (disponibles en modo fiesta o para borrar)",
                disliked.len()
            ),
            tracks: disliked,
        });
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_track(id: i64, artist: &str, title: &str, genre: &str, year: i32) -> Track {
        Track {
            id,
            path: format!("/music/{artist}/{title}.flac"),
            title: title.into(),
            artist: artist.into(),
            album: "Test".into(),
            album_artist: None,
            genre: Some(genre.into()),
            year: Some(year),
            track_number: Some(1),
            disc_number: Some(1),
            duration_ms: 200_000,
            bitrate_kbps: Some(900),
            sample_rate_hz: Some(44100),
            channels: Some(2),
            format: "flac".into(),
            file_size: 1000,
            mtime_secs: 0,
            cover_path: None,
            has_embedded_cover: false,
            mood_path: None,
            rg_track_gain_db: None,
            rg_track_peak: None,
            rg_album_gain_db: None,
            rg_album_peak: None,
            play_count: 1,
            rating: 0,
        }
    }

    #[test]
    fn dislike_excludes_from_normal_mix_but_keeps_available_for_party_mode() {
        let tracks = vec![
            mk_track(1, "Kraftwerk", "Autobahn", "Electronic", 1974),
            mk_track(2, "Daft Punk", "One More Time", "Electronic", 2000),
            mk_track(3, "Guest", "Party Hit", "Pop", 2020),
            mk_track(4, "Ainsuca", "Canto", "Ambient", 2025),
        ];
        let now = 1_750_000_000;
        let reactions = vec![
            TrackReaction {
                track_uid: track_uid_for_track(&tracks[0]),
                artist: "Kraftwerk".into(),
                title: "Autobahn".into(),
                album: "Autobahn".into(),
                genre: Some("Electronic".into()),
                year: Some(1974),
                source: "local".into(),
                stream_url: None,
                artwork_url: None,
                duration_ms: 200_000,
                vote: 1,
                is_favorite: true,
                updated_at: now,
            },
            TrackReaction {
                track_uid: track_uid_for_track(&tracks[2]),
                artist: "Guest".into(),
                title: "Party Hit".into(),
                album: "Hits".into(),
                genre: Some("Pop".into()),
                year: Some(2020),
                source: "local".into(),
                stream_url: None,
                artwork_url: None,
                duration_ms: 200_000,
                vote: -1,
                is_favorite: false,
                updated_at: now,
            },
        ];
        let profile = build_taste_profile(&reactions, &[], now);
        assert!(score_track(&tracks[2], &profile, 3, false).is_none());
        assert!(score_track(&tracks[2], &profile, 3, true).is_some());
        assert!(
            score_track(&tracks[1], &profile, 3, false).unwrap()
                > score_track(&tracks[3], &profile, 3, false).unwrap()
        );
        let mixes = suggest_smart_mixes(&tracks, &reactions, &[], now, 3, false);
        assert!(mixes.iter().any(|m| m.name == "Favoritas"));
        assert!(mixes.iter().any(|m| m.name.starts_with("No me gusta")));
    }
}
