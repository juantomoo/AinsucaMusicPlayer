use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

use crate::duplicates::normalize_key_part;
use crate::error::{LibraryError, Result};
use crate::model::Track;
use crate::moodbar::Moodbar;

/// Playlist generada automáticamente por el motor de sugerencias locales.
#[derive(Debug, Clone)]
pub struct SuggestedPlaylist {
    pub name: String,
    pub reason: String,
    pub tracks: Vec<Track>,
}

/// Resultado de importar un archivo `.m3u` / `.m3u8` / `.pls`.
#[derive(Debug, Clone)]
pub struct ImportedPlaylist {
    pub name: String,
    pub track_ids: Vec<i64>,
    pub skipped: usize,
}

/// Exporta una playlist a formato estándar `#EXTM3U` (`.m3u8`).
pub fn export_playlist_m3u8(path: &Path, name: &str, tracks: &[Track]) -> Result<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|source| LibraryError::Io {
            path: parent.to_path_buf(),
            source,
        })?;
    }
    let clean_name: String = name
        .chars()
        .filter(|&c| c != '\r' && c != '\n')
        .collect();
    let mut out = String::with_capacity(tracks.len() * 120 + 64);
    out.push_str("#EXTM3U\n");
    out.push_str(&format!("#PLAYLIST:{clean_name}\n"));
    for t in tracks {
        let secs = (t.duration_ms / 1000) as i64;
        let a: String = t.artist.chars().filter(|&c| c != '\r' && c != '\n').collect();
        let ti: String = t.title.chars().filter(|&c| c != '\r' && c != '\n').collect();
        out.push_str(&format!("#EXTINF:{secs},{a} - {ti}\n"));
        out.push_str(&t.path);
        out.push('\n');
    }
    let tmp = path.with_extension(format!(
        "{}.tmp",
        path.extension().and_then(|s| s.to_str()).unwrap_or("m3u8")
    ));
    fs::write(&tmp, out).map_err(|source| LibraryError::Io {
        path: tmp.clone(),
        source,
    })?;
    fs::rename(&tmp, path).map_err(|source| {
        let _ = fs::remove_file(&tmp);
        LibraryError::Io {
            path: path.to_path_buf(),
            source,
        }
    })
}

/// Importa una playlist `.m3u`, `.m3u8` o `.pls` emparejando cada entrada con pistas en `library`.
pub fn import_playlist_file(path: &Path, library: &[Track]) -> Result<ImportedPlaylist> {
    const MAX_PLAYLIST_BYTES: u64 = 10 * 1024 * 1024;
    let meta = fs::metadata(path).map_err(|source| LibraryError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    if meta.len() > MAX_PLAYLIST_BYTES {
        return Err(LibraryError::Io {
            path: path.to_path_buf(),
            source: std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "el archivo de playlist excede 10 MiB",
            ),
        });
    }
    let raw = fs::read_to_string(path).map_err(|source| LibraryError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    let base_dir = path.parent().unwrap_or_else(|| Path::new("."));
    let mut name = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Playlist importada".into());

    let mut by_path: HashMap<&str, i64> = HashMap::with_capacity(library.len());
    let mut by_filename: HashMap<String, i64> = HashMap::with_capacity(library.len());
    let mut by_artist_title: HashMap<String, i64> = HashMap::with_capacity(library.len());
    for t in library {
        by_path.insert(t.path.as_str(), t.id);
        if let Some(fname) = Path::new(&t.path).file_name().and_then(|n| n.to_str()) {
            by_filename.entry(fname.to_lowercase()).or_insert(t.id);
        }
        let key = format!(
            "{}::{}",
            normalize_key_part(&t.artist),
            normalize_key_part(&t.title)
        );
        by_artist_title.entry(key).or_insert(t.id);
    }

    if path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("json"))
    {
        return import_json_playlist(&raw, library, name);
    }

    let is_pls = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("pls"));

    let mut entries: Vec<String> = Vec::new();
    let mut extinf_hints: Vec<Option<(String, String)>> = Vec::new();
    let mut pending_hint: Option<(String, String)> = None;
    let mut pls_files: Vec<(usize, String)> = Vec::new();
    let mut pls_titles: HashMap<usize, (String, String)> = HashMap::new();

    for line in raw.lines() {
        let trimmed = line.trim().trim_start_matches('\u{feff}');
        if trimmed.is_empty() {
            continue;
        }
        if is_pls {
            if let Some(rest) = trimmed.strip_prefix("Title")
                && let Some((idx_s, val)) = rest.split_once('=')
                && let Ok(idx) = idx_s.trim().parse::<usize>()
                && let Some((a, t)) = val.split_once(" - ")
            {
                pls_titles.insert(idx, (a.trim().to_string(), t.trim().to_string()));
            } else if let Some(rest) = trimmed.strip_prefix("File")
                && let Some((idx_s, val)) = rest.split_once('=')
                && let Ok(idx) = idx_s.trim().parse::<usize>()
            {
                pls_files.push((idx, val.trim().to_string()));
            }
            continue;
        }

        if let Some(pl_name) = trimmed.strip_prefix("#PLAYLIST:") {
            let cleaned = pl_name.trim();
            if !cleaned.is_empty() {
                name = cleaned.to_string();
            }
            continue;
        }
        if let Some(info) = trimmed.strip_prefix("#EXTINF:") {
            if let Some((_, label)) = info.split_once(',')
                && let Some((a, t)) = label.split_once(" - ")
            {
                pending_hint = Some((a.trim().to_string(), t.trim().to_string()));
            }
            continue;
        }
        if trimmed.starts_with('#') {
            continue;
        }
        entries.push(trimmed.to_string());
        extinf_hints.push(pending_hint.take());
    }

    if is_pls {
        pls_files.sort_by_key(|(idx, _)| *idx);
        for (idx, file) in pls_files {
            entries.push(file);
            extinf_hints.push(pls_titles.remove(&idx));
        }
    }

    let mut track_ids = Vec::new();
    let mut skipped = 0usize;
    for (entry, hint) in entries.into_iter().zip(extinf_hints) {
        let entry_path = Path::new(&entry);
        let resolved = if entry_path.is_absolute() {
            entry_path.to_path_buf()
        } else {
            base_dir.join(entry_path)
        };
        let resolved_str = resolved.to_string_lossy();
        let matched = by_path
            .get(entry.as_str())
            .copied()
            .or_else(|| by_path.get(resolved_str.as_ref()).copied())
            .or_else(|| {
                resolved
                    .canonicalize()
                    .ok()
                    .and_then(|c| by_path.get(c.to_string_lossy().as_ref()).copied())
            })
            .or_else(|| {
                hint.and_then(|(a, t)| {
                    let k = format!("{}::{}", normalize_key_part(&a), normalize_key_part(&t));
                    by_artist_title.get(&k).copied()
                })
            })
            .or_else(|| {
                entry_path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .and_then(|f| by_filename.get(&f.to_lowercase()).copied())
            });

        if let Some(id) = matched {
            track_ids.push(id);
        } else {
            skipped += 1;
        }
    }

    Ok(ImportedPlaylist {
        name,
        track_ids,
        skipped,
    })
}

/// Importa una playlist en JSON (compatible con `PWA-MusicPlayer` y exportaciones de Ainsuca).
pub fn import_json_playlist(
    raw: &str,
    library: &[Track],
    fallback_name: String,
) -> Result<ImportedPlaylist> {
    let val: serde_json::Value = serde_json::from_str(raw).map_err(|e| LibraryError::Io {
        path: std::path::PathBuf::from("playlist.json"),
        source: std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string()),
    })?;
    let name = val
        .get("name")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .unwrap_or(fallback_name);

    let items = val
        .get("tracks")
        .or_else(|| val.get("songs"))
        .or_else(|| val.get("items"))
        .and_then(|v| v.as_array())
        .or_else(|| val.as_array());

    let mut by_path: HashMap<&str, i64> = HashMap::with_capacity(library.len());
    let mut by_artist_title: HashMap<String, i64> = HashMap::with_capacity(library.len());
    for t in library {
        by_path.insert(t.path.as_str(), t.id);
        by_artist_title.entry(format!(
            "{}::{}",
            normalize_key_part(&t.artist),
            normalize_key_part(&t.title)
        )).or_insert(t.id);
    }

    let mut track_ids = Vec::new();
    let mut skipped = 0usize;
    if let Some(arr) = items {
        for it in arr {
            let p = it.get("path").and_then(|v| v.as_str()).unwrap_or("");
            let a = it.get("artist").and_then(|v| v.as_str()).unwrap_or("");
            let ti = it.get("title").and_then(|v| v.as_str()).unwrap_or("");
            let matched = if !p.is_empty() {
                by_path.get(p).copied()
            } else {
                None
            }
            .or_else(|| {
                if !a.is_empty() && !ti.is_empty() {
                    let k = format!("{}::{}", normalize_key_part(a), normalize_key_part(ti));
                    by_artist_title.get(&k).copied()
                } else {
                    None
                }
            });
            if let Some(id) = matched {
                track_ids.push(id);
            } else {
                skipped += 1;
            }
        }
    }
    Ok(ImportedPlaylist {
        name,
        track_ids,
        skipped,
    })
}

fn pick_diverse(mut candidates: Vec<Track>, max_per_artist: usize, limit: usize) -> Vec<Track> {
    let mut artist_counts: HashMap<String, usize> = HashMap::new();
    let mut out = Vec::new();
    for t in candidates.drain(..) {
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

/// Genera playlists inteligentes deterministas a partir de la biblioteca local
/// (reproducciones, Hi-Fi, décadas, géneros principales, redescubrimiento y tono Moodbar).
pub fn suggest_playlists(tracks: &[Track]) -> Vec<SuggestedPlaylist> {
    if tracks.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();

    // 1. Más escuchadas
    let mut played: Vec<Track> = tracks.iter().filter(|t| t.play_count > 0).cloned().collect();
    if played.len() >= 2 {
        played.sort_by(|a, b| b.play_count.cmp(&a.play_count).then_with(|| a.title.cmp(&b.title)));
        played.truncate(25);
        out.push(SuggestedPlaylist {
            name: "Más escuchadas".into(),
            reason: format!("Tus {} canciones más reproducidas", played.len()),
            tracks: played,
        });
    }

    // 2. Sesión Hi-Fi sin pérdida
    let hifi: Vec<Track> = tracks
        .iter()
        .filter(|t| matches!(t.format.as_str(), "flac" | "wav" | "alac" | "aiff" | "wv"))
        .cloned()
        .collect();
    if hifi.len() >= 3 {
        let picked = pick_diverse(hifi, 4, 35);
        out.push(SuggestedPlaylist {
            name: "Sesión Hi-Fi sin pérdida".into(),
            reason: format!("{} pistas en formato lossless", picked.len()),
            tracks: picked,
        });
    }

    // 3. Redescubrimiento (pistas nunca reproducidas, variadas por artista)
    let mut unheard: Vec<Track> = tracks.iter().filter(|t| t.play_count == 0).cloned().collect();
    if unheard.len() >= 6 {
        // Mezcla determinista ligera basada en hash del id/título para no listar siempre la A.
        unheard.sort_by_key(|t| {
            let mut h: u64 = 0xcbf2_9ce4_8422_2325 ^ (t.id as u64);
            for b in t.title.bytes().chain(t.artist.bytes()) {
                h = h.wrapping_mul(0x100000001b3) ^ b as u64;
            }
            h
        });
        let picked = pick_diverse(unheard, 1, 25);
        out.push(SuggestedPlaylist {
            name: "Redescubrir tu archivo".into(),
            reason: "Canciones sin reproducir, una por artista".into(),
            tracks: picked,
        });
    }

    // 4. Por década (top 3 décadas con >= 5 pistas)
    let mut by_decade: HashMap<i32, Vec<Track>> = HashMap::new();
    for t in tracks {
        if let Some(y) = t.year
            && (1950..=2035).contains(&y)
        {
            by_decade.entry((y / 10) * 10).or_default().push(t.clone());
        }
    }
    let mut decades: Vec<(i32, Vec<Track>)> = by_decade
        .into_iter()
        .filter(|(_, list)| list.len() >= 5)
        .collect();
    decades.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then_with(|| a.0.cmp(&b.0)));
    for (dec, mut list) in decades.into_iter().take(3) {
        list.sort_by(|a, b| a.artist.cmp(&b.artist).then_with(|| a.title.cmp(&b.title)));
        let picked = pick_diverse(list, 2, 28);
        if picked.len() >= 4 {
            out.push(SuggestedPlaylist {
                name: format!("Años {dec}s"),
                reason: format!("Selección variada de la década de {dec}"),
                tracks: picked,
            });
        }
    }

    // 5. Por género (top 3 géneros con >= 5 pistas)
    let mut by_genre: HashMap<String, (String, Vec<Track>)> = HashMap::new();
    for t in tracks {
        if let Some(ref g) = t.genre {
            let clean = g.split([';', '/', ',']).next().unwrap_or(g).trim();
            if clean.len() < 3 || clean.eq_ignore_ascii_case("other") || clean.eq_ignore_ascii_case("unknown") {
                continue;
            }
            let key = normalize_key_part(clean);
            if key.is_empty() {
                continue;
            }
            by_genre
                .entry(key)
                .or_insert_with(|| (clean.to_string(), Vec::new()))
                .1
                .push(t.clone());
        }
    }
    let mut genres: Vec<(String, Vec<Track>)> = by_genre
        .into_values()
        .filter(|(_, list)| list.len() >= 5)
        .collect();
    genres.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then_with(|| a.0.cmp(&b.0)));
    for (genre_label, list) in genres.into_iter().take(3) {
        let picked = pick_diverse(list, 2, 26);
        if picked.len() >= 4 {
            out.push(SuggestedPlaylist {
                name: format!("Pulso {genre_label}"),
                reason: format!("Mezcla automática de {genre_label}"),
                tracks: picked,
            });
        }
    }

    // 6. Atmósfera cromática vía Moodbar (muestreo rápido de hasta 140 archivos .mood)
    let mut nocturnal = Vec::new();
    let mut luminous = Vec::new();
    let mut checked = 0usize;
    let mut seen_artists_mood: HashSet<String> = HashSet::new();
    for t in tracks {
        if checked >= 140 {
            break;
        }
        let Some(ref mp) = t.mood_path else {
            continue;
        };
        let ak = normalize_key_part(&t.artist);
        if !seen_artists_mood.insert(ak) {
            continue;
        }
        if let Ok(mood) = Moodbar::from_path(Path::new(mp)) {
            checked += 1;
            let mut sum_lum = 0.0_f32;
            for &[r, g, b] in &mood.samples {
                sum_lum += 0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32;
            }
            let avg_lum = sum_lum / mood.samples.len().max(1) as f32;
            if avg_lum < 105.0 && nocturnal.len() < 22 {
                nocturnal.push(t.clone());
            } else if avg_lum >= 152.0 && luminous.len() < 22 {
                luminous.push(t.clone());
            }
        }
    }
    if nocturnal.len() >= 4 {
        out.push(SuggestedPlaylist {
            name: "Atmósfera nocturna".into(),
            reason: "Perfil espectral oscuro y contenido (Moodbar)".into(),
            tracks: nocturnal,
        });
    }
    if luminous.len() >= 4 {
        out.push(SuggestedPlaylist {
            name: "Energía luminosa".into(),
            reason: "Perfil espectral brillante e intenso (Moodbar)".into(),
            tracks: luminous,
        });
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk(id: i64, title: &str, artist: &str, year: i32, genre: &str, plays: u64, format: &str) -> Track {
        Track {
            id,
            path: format!("/music/{artist}/{title}.{format}"),
            title: title.into(),
            artist: artist.into(),
            album: format!("Alb {artist}"),
            album_artist: None,
            genre: Some(genre.into()),
            year: Some(year),
            track_number: Some(1),
            disc_number: Some(1),
            duration_ms: 210_000,
            bitrate_kbps: Some(320),
            sample_rate_hz: Some(44_100),
            channels: Some(2),
            format: format.into(),
            file_size: 5_000_000,
            mtime_secs: 0,
            cover_path: None,
            has_embedded_cover: false,
            mood_path: None,
            rg_track_gain_db: None,
            rg_track_peak: None,
            rg_album_gain_db: None,
            rg_album_peak: None,
            play_count: plays,
            rating: 0,
        }
    }

    #[test]
    fn export_and_import_m3u8_roundtrip() {
        let lib = vec![
            mk(1, "Canto", "Ainsuca", 2024, "Ambient", 3, "flac"),
            mk(2, "Brisa", "Nydia", 2022, "Folk", 1, "mp3"),
        ];
        let tmp = std::env::temp_dir().join("ainsuca_test_playlist.m3u8");
        export_playlist_m3u8(&tmp, "Mi Lista", &lib).unwrap();
        let imported = import_playlist_file(&tmp, &lib).unwrap();
        let _ = fs::remove_file(&tmp);
        assert_eq!(imported.name, "Mi Lista");
        assert_eq!(imported.track_ids, vec![1, 2]);
        assert_eq!(imported.skipped, 0);
    }

    #[test]
    fn suggests_playlists_from_metadata() {
        let mut lib = Vec::new();
        for i in 0..8 {
            lib.push(mk(i + 1, &format!("Song {i}"), &format!("Art {i}"), 1984, "Post-Punk", if i < 2 { 5 } else { 0 }, if i < 3 { "flac" } else { "mp3" }));
        }
        let s = suggest_playlists(&lib);
        assert!(s.iter().any(|p| p.name == "Más escuchadas"));
        assert!(s.iter().any(|p| p.name == "Sesión Hi-Fi sin pérdida"));
        assert!(s.iter().any(|p| p.name == "Años 1980s"));
        assert!(s.iter().any(|p| p.name == "Pulso Post-Punk"));
        assert!(s.iter().any(|p| p.name == "Redescubrir tu archivo"));
    }
}
