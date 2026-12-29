use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackInput {
    pub path: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_artist: Option<String>,
    pub genre: Option<String>,
    pub year: Option<i32>,
    pub track_number: Option<u32>,
    pub disc_number: Option<u32>,
    pub duration_ms: u64,
    pub bitrate_kbps: Option<u32>,
    pub sample_rate_hz: Option<u32>,
    pub channels: Option<u8>,
    pub format: String,
    pub file_size: u64,
    pub mtime_secs: i64,
    pub cover_path: Option<String>,
    pub has_embedded_cover: bool,
    pub mood_path: Option<String>,
    pub rg_track_gain_db: Option<f64>,
    pub rg_track_peak: Option<f64>,
    pub rg_album_gain_db: Option<f64>,
    pub rg_album_peak: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Track {
    pub id: i64,
    pub path: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_artist: Option<String>,
    pub genre: Option<String>,
    pub year: Option<i32>,
    pub track_number: Option<u32>,
    pub disc_number: Option<u32>,
    pub duration_ms: u64,
    pub bitrate_kbps: Option<u32>,
    pub sample_rate_hz: Option<u32>,
    pub channels: Option<u8>,
    pub format: String,
    pub file_size: u64,
    pub mtime_secs: i64,
    pub cover_path: Option<String>,
    pub has_embedded_cover: bool,
    pub mood_path: Option<String>,
    pub rg_track_gain_db: Option<f64>,
    pub rg_track_peak: Option<f64>,
    pub rg_album_gain_db: Option<f64>,
    pub rg_album_peak: Option<f64>,
    pub play_count: u64,
    pub rating: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Playlist {
    pub id: i64,
    pub name: String,
    pub description: Option<String>,
    pub track_count: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FormatCount {
    pub format: String,
    pub count: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlbumSummary {
    pub album: String,
    pub artist: String,
    pub year: Option<i32>,
    pub track_count: u64,
    pub duration_ms: u64,
    pub representative_path: String,
    pub cover_path: Option<String>,
    pub has_embedded_cover: bool,
    pub format: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArtistSummary {
    pub artist: String,
    pub track_count: u64,
    pub album_count: u64,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LibraryStats {
    pub total_tracks: u64,
    pub total_artists: u64,
    pub total_albums: u64,
    pub total_duration_ms: u64,
    pub total_size_bytes: u64,
    pub with_embedded_cover: u64,
    pub with_external_cover: u64,
    pub with_moodbar: u64,
    pub with_replaygain: u64,
    pub formats: Vec<FormatCount>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ScanReport {
    pub scanned_files: u64,
    pub added_or_updated: u64,
    pub skipped_unchanged: u64,
    pub pruned_missing: u64,
    pub errors: Vec<String>,
    pub elapsed_ms: u128,
}
