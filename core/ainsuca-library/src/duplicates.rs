use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::model::Track;

const LOSSLESS_FORMATS: &[&str] = &["flac", "wav", "alac", "aiff", "aif", "wv"];
const DURATION_TOLERANCE_MS: u64 = 2_500;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DuplicateGroup {
    pub artist: String,
    pub title: String,
    pub recommended_keep_path: String,
    pub reclaimable_bytes: u64,
    pub tracks: Vec<Track>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DuplicateReport {
    pub groups: Vec<DuplicateGroup>,
    pub duplicate_group_count: usize,
    pub redundant_file_count: usize,
    pub total_reclaimable_bytes: u64,
}

fn fold_spanish_char(c: char) -> Option<char> {
    let mapped = match c {
        'á' | 'à' | 'ä' | 'â' | 'ã' | 'å' | 'Á' | 'À' | 'Ä' | 'Â' | 'Ã' | 'Å' => 'a',
        'é' | 'è' | 'ë' | 'ê' | 'É' | 'È' | 'Ë' | 'Ê' => 'e',
        'í' | 'ì' | 'ï' | 'î' | 'Í' | 'Ì' | 'Ï' | 'Î' => 'i',
        'ó' | 'ò' | 'ö' | 'ô' | 'õ' | 'Ó' | 'Ò' | 'Ö' | 'Ô' | 'Õ' => 'o',
        'ú' | 'ù' | 'ü' | 'û' | 'Ú' | 'Ù' | 'Ü' | 'Û' => 'u',
        'ñ' | 'Ñ' => 'n',
        'ç' | 'Ç' => 'c',
        other if other.is_alphanumeric() => {
            return other.to_lowercase().next();
        }
        _ => return None,
    };
    Some(mapped)
}

/// Normaliza cadenas para agrupar posibles duplicados (sin tildes, minúsculas, puntuación colapsada).
pub fn normalize_key_part(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut last_was_space = true;
    for ch in raw.chars() {
        if let Some(norm) = fold_spanish_char(ch) {
            out.push(norm);
            last_was_space = false;
        } else if !last_was_space {
            out.push(' ');
            last_was_space = true;
        }
    }
    out.trim_end().to_string()
}

/// Puntaje determinista para sugerir qué copia conservar (solo lectura, nunca borra archivos).
pub fn quality_score(t: &Track) -> (u8, u32, u8, u8, u64) {
    let is_lossless = LOSSLESS_FORMATS.contains(&t.format.as_str()) as u8;
    let bitrate = t.bitrate_kbps.unwrap_or(0);
    let has_mood = t.mood_path.is_some() as u8;
    let has_cover = (t.has_embedded_cover || t.cover_path.is_some()) as u8;
    (is_lossless, bitrate, has_mood, has_cover, t.file_size)
}

/// Agrupa pistas duplicadas por `(artista normalizado, título normalizado)` y proximidad de duración (±2.5 s).
pub fn find_duplicates(tracks: Vec<Track>) -> DuplicateReport {
    let mut buckets: HashMap<(String, String), Vec<Track>> = HashMap::new();
    for track in tracks {
        let artist_key = normalize_key_part(&track.artist);
        let title_key = normalize_key_part(&track.title);
        if artist_key.is_empty() || title_key.is_empty() {
            continue;
        }
        buckets
            .entry((artist_key, title_key))
            .or_default()
            .push(track);
    }

    let mut groups = Vec::new();
    let mut redundant_file_count = 0usize;
    let mut total_reclaimable_bytes = 0u64;

    for (_, mut list) in buckets {
        if list.len() < 2 {
            continue;
        }
        // Ordenar por duración para agrupar en clusters continuos dentro de la tolerancia.
        list.sort_by_key(|t| t.duration_ms);
        let mut clusters: Vec<Vec<Track>> = Vec::new();
        for track in list {
            let fits_last = clusters
                .last()
                .and_then(|c| c.first())
                .is_some_and(|anchor| {
                    track.duration_ms.saturating_sub(anchor.duration_ms) <= DURATION_TOLERANCE_MS
                });
            if fits_last && let Some(last) = clusters.last_mut() {
                last.push(track);
            } else {
                clusters.push(vec![track]);
            }
        }

        for mut cluster in clusters {
            if cluster.len() < 2 {
                continue;
            }
            cluster.sort_by(|a, b| quality_score(b).cmp(&quality_score(a)));
            let keep_path = cluster[0].path.clone();
            let artist = cluster[0].artist.clone();
            let title = cluster[0].title.clone();
            let reclaimable: u64 = cluster[1..].iter().map(|t| t.file_size).sum();

            redundant_file_count += cluster.len() - 1;
            total_reclaimable_bytes += reclaimable;
            groups.push(DuplicateGroup {
                artist,
                title,
                recommended_keep_path: keep_path,
                reclaimable_bytes: reclaimable,
                tracks: cluster,
            });
        }
    }

    groups.sort_by(|a, b| {
        b.reclaimable_bytes
            .cmp(&a.reclaimable_bytes)
            .then_with(|| a.artist.cmp(&b.artist))
            .then_with(|| a.title.cmp(&b.title))
    });

    DuplicateReport {
        duplicate_group_count: groups.len(),
        redundant_file_count,
        total_reclaimable_bytes,
        groups,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_track(id: i64, path: &str, artist: &str, title: &str, fmt: &str, br: u32, dur: u64, size: u64) -> Track {
        Track {
            id,
            path: path.into(),
            title: title.into(),
            artist: artist.into(),
            album: "A".into(),
            album_artist: None,
            genre: None,
            year: None,
            track_number: None,
            disc_number: None,
            duration_ms: dur,
            bitrate_kbps: Some(br),
            sample_rate_hz: Some(44_100),
            channels: Some(2),
            format: fmt.into(),
            file_size: size,
            mtime_secs: 0,
            cover_path: None,
            has_embedded_cover: false,
            mood_path: None,
            rg_track_gain_db: None,
            rg_track_peak: None,
            rg_album_gain_db: None,
            rg_album_peak: None,
            play_count: 0,
            rating: 0,
        }
    }

    #[test]
    fn groups_accents_punctuation_and_prefers_lossless() {
        let tracks = vec![
            mk_track(1, "/a/song.mp3", "Charly García", "Canción!", "mp3", 320, 180_000, 7_000_000),
            mk_track(2, "/b/song.flac", "Charly Garcia", "Cancion", "flac", 900, 181_500, 25_000_000),
            mk_track(3, "/c/live.mp3", "Charly Garcia", "Cancion", "mp3", 320, 240_000, 9_000_000),
        ];
        let report = find_duplicates(tracks);
        assert_eq!(report.duplicate_group_count, 1);
        assert_eq!(report.redundant_file_count, 1);
        assert_eq!(report.groups[0].recommended_keep_path, "/b/song.flac");
        assert_eq!(report.total_reclaimable_bytes, 7_000_000);
    }
}
