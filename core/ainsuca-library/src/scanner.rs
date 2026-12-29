use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Instant, UNIX_EPOCH};

use lofty::prelude::*;
use lofty::probe::Probe;
use lofty::tag::ItemKey;
use walkdir::WalkDir;

use crate::db::LibraryDb;
use crate::error::{LibraryError, Result};
use crate::model::{ScanReport, TrackInput};
use crate::moodbar::find_sidecar_moodbar;

pub const SUPPORTED_EXTENSIONS: &[&str] = &[
    "mp3", "flac", "wav", "ogg", "oga", "opus", "m4a", "mp4", "aac", "alac", "aiff", "aif", "wv",
    "mpc",
];

const IMAGE_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "webp"];
const PREFERRED_COVER_STEMS: &[&str] = &["cover", "folder", "front", "album", "albumart"];

pub fn is_supported_audio(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|ext| {
            let lower = ext.to_ascii_lowercase();
            SUPPORTED_EXTENSIONS.contains(&lower.as_str())
        })
        .unwrap_or(false)
}

#[derive(Default)]
struct DirIndex {
    mood_files_lower: HashMap<String, PathBuf>,
    cover_path: Option<PathBuf>,
}

fn build_dir_index(dir: &Path, is_root: bool) -> DirIndex {
    let mut index = DirIndex::default();
    let Ok(entries) = fs::read_dir(dir) else {
        return index;
    };

    let mut image_candidates: Vec<(u8, String, PathBuf)> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let lower_name = name.to_lowercase();
        if lower_name.ends_with(".mood") {
            index.mood_files_lower.insert(lower_name, path);
            continue;
        }
        if is_root {
            continue;
        }
        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            let ext_lower = ext.to_ascii_lowercase();
            if IMAGE_EXTENSIONS.contains(&ext_lower.as_str()) {
                let stem_lower = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .map(|s| s.to_ascii_lowercase())
                    .unwrap_or_default();
                let priority = PREFERRED_COVER_STEMS
                    .iter()
                    .position(|p| *p == stem_lower)
                    .map(|i| i as u8)
                    .unwrap_or(100);
                image_candidates.push((priority, lower_name, path));
            }
        }
    }

    image_candidates.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    index.cover_path = image_candidates.into_iter().next().map(|(_, _, p)| p);
    index
}

fn parse_artist_title_from_stem(path: &Path) -> (String, String) {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Desconocido")
        .trim();
    if let Some((artist, title)) = stem.split_once(" - ") {
        let a = artist.trim();
        let t = title.trim();
        if !a.is_empty() && !t.is_empty() {
            return (a.to_string(), t.to_string());
        }
    }
    let fallback_artist = path
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Artista desconocido".to_string());
    (fallback_artist, stem.to_string())
}

fn parse_rg_db(raw: &str) -> Option<f64> {
    let cleaned = raw
        .trim()
        .trim_end_matches(|c: char| c.is_ascii_alphabetic() || c.is_whitespace());
    cleaned.parse::<f64>().ok().filter(|v| v.is_finite())
}

fn parse_rg_peak(raw: &str) -> Option<f64> {
    raw.trim()
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite() && *v > 0.0)
}

fn extract_track_input(
    path: &Path,
    file_size: u64,
    mtime_secs: i64,
    dir_index: &DirIndex,
) -> TrackInput {
    let format = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_else(|| "unknown".to_string());

    let (fallback_artist, fallback_title) = parse_artist_title_from_stem(path);
    let fallback_album = path
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Álbum desconocido".to_string());

    let mut input = TrackInput {
        path: path.to_string_lossy().into_owned(),
        title: fallback_title,
        artist: fallback_artist,
        album: fallback_album,
        album_artist: None,
        genre: None,
        year: None,
        track_number: None,
        disc_number: None,
        duration_ms: 0,
        bitrate_kbps: None,
        sample_rate_hz: None,
        channels: None,
        format,
        file_size,
        mtime_secs,
        cover_path: dir_index
            .cover_path
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned()),
        has_embedded_cover: false,
        mood_path: find_sidecar_moodbar(path, Some(&dir_index.mood_files_lower))
            .map(|p| p.to_string_lossy().into_owned()),
        rg_track_gain_db: None,
        rg_track_peak: None,
        rg_album_gain_db: None,
        rg_album_peak: None,
    };

    let Ok(probe) = Probe::open(path) else {
        return input;
    };
    let Ok(tagged_file) = probe.read() else {
        return input;
    };

    let props = tagged_file.properties();
    input.duration_ms = props.duration().as_millis() as u64;
    input.bitrate_kbps = props.audio_bitrate().or_else(|| props.overall_bitrate());
    input.sample_rate_hz = props.sample_rate();
    input.channels = props.channels();

    if let Some(tag) = tagged_file
        .primary_tag()
        .or_else(|| tagged_file.first_tag())
    {
        if let Some(v) = tag.title().filter(|s| !s.trim().is_empty()) {
            input.title = v.trim().to_string();
        }
        if let Some(v) = tag.artist().filter(|s| !s.trim().is_empty()) {
            input.artist = v.trim().to_string();
        }
        if let Some(v) = tag.album().filter(|s| !s.trim().is_empty()) {
            input.album = v.trim().to_string();
        }
        if let Some(v) = tag
            .get_string(ItemKey::AlbumArtist)
            .filter(|s| !s.trim().is_empty())
        {
            input.album_artist = Some(v.trim().to_string());
        }
        if let Some(v) = tag.genre().filter(|s| !s.trim().is_empty()) {
            input.genre = Some(v.trim().to_string());
        }
        input.year = tag.date().map(|d| d.year as i32);
        input.track_number = tag.track();
        input.disc_number = tag.disk();
        input.has_embedded_cover = !tag.pictures().is_empty();

        input.rg_track_gain_db = tag
            .get_string(ItemKey::ReplayGainTrackGain)
            .and_then(parse_rg_db);
        input.rg_track_peak = tag
            .get_string(ItemKey::ReplayGainTrackPeak)
            .and_then(parse_rg_peak);
        input.rg_album_gain_db = tag
            .get_string(ItemKey::ReplayGainAlbumGain)
            .and_then(parse_rg_db);
        input.rg_album_peak = tag
            .get_string(ItemKey::ReplayGainAlbumPeak)
            .and_then(parse_rg_peak);
    }

    input
}

/// Escanea `root` de forma incremental y actualiza `db` dentro de una transacción.
pub fn scan_directory(db: &mut LibraryDb, root: &Path, prune_missing: bool) -> Result<ScanReport> {
    if !root.is_dir() {
        return Err(LibraryError::InvalidDirectory(root.to_path_buf()));
    }
    let start = Instant::now();
    let existing_fp = db.existing_fingerprints()?;
    let mut seen_paths = std::collections::HashSet::new();
    let mut dir_cache: HashMap<PathBuf, DirIndex> = HashMap::new();
    let mut pending_batch: Vec<TrackInput> = Vec::new();
    let mut report = ScanReport::default();

    for entry in WalkDir::new(root).follow_links(false) {
        let entry = match entry {
            Ok(e) => e,
            Err(err) => {
                report.errors.push(err.to_string());
                continue;
            }
        };
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        if !is_supported_audio(path) {
            continue;
        }
        report.scanned_files += 1;

        let path_str = path.to_string_lossy().into_owned();
        seen_paths.insert(path_str.clone());

        let meta = match entry.metadata() {
            Ok(m) => m,
            Err(err) => {
                report.errors.push(format!("{path_str}: {err}"));
                continue;
            }
        };
        let file_size = meta.len();
        let mtime_secs = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);

        if existing_fp.get(&path_str) == Some(&(file_size, mtime_secs)) {
            report.skipped_unchanged += 1;
            continue;
        }

        let parent = path.parent().unwrap_or(root);
        let dir_index = dir_cache
            .entry(parent.to_path_buf())
            .or_insert_with(|| {
                // Solo ignora imágenes en la raíz cuando hay subdirectorios (evita perder cover.jpg al escanear un álbum suelto).
                let has_subdirs = parent == root
                    && fs::read_dir(root)
                        .ok()
                        .is_some_and(|it| it.flatten().any(|e| e.path().is_dir()));
                build_dir_index(parent, has_subdirs)
            });

        let track = extract_track_input(path, file_size, mtime_secs, dir_index);
        pending_batch.push(track);
        if pending_batch.len() >= 250 {
            let chunk = std::mem::take(&mut pending_batch);
            report.added_or_updated += db.upsert_tracks(&chunk)? as u64;
        }
    }

    if !pending_batch.is_empty() {
        report.added_or_updated += db.upsert_tracks(&pending_batch)? as u64;
    }

    if prune_missing {
        let stale: Vec<String> = existing_fp
            .keys()
            .filter(|p| Path::new(p.as_str()).starts_with(root) && !seen_paths.contains(*p))
            .cloned()
            .collect();
        if !stale.is_empty() {
            report.pruned_missing = db.delete_paths(&stale)? as u64;
        }
    }

    report.elapsed_ms = start.elapsed().as_millis();
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_replaygain_strings() {
        assert_eq!(parse_rg_db("-6.42 dB"), Some(-6.42));
        assert_eq!(parse_rg_db("+1.5dB"), Some(1.5));
        assert_eq!(parse_rg_db("invalid"), None);
        assert_eq!(parse_rg_peak("0.987654"), Some(0.987654));
        assert_eq!(parse_rg_peak("0.0"), None);
    }

    #[test]
    fn infers_artist_and_title_from_filename() {
        let (a, t) = parse_artist_title_from_stem(Path::new("/Music/ABBA/ABBA - Dancing Queen.mp3"));
        assert_eq!(a, "ABBA");
        assert_eq!(t, "Dancing Queen");

        let (a2, t2) = parse_artist_title_from_stem(Path::new("/Music/Charly/Track01.flac"));
        assert_eq!(a2, "Charly");
        assert_eq!(t2, "Track01");
    }
}
