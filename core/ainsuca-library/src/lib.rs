pub mod cover;
pub mod db;
pub mod duplicates;
pub mod enrich;
pub mod error;
pub mod model;
pub mod moodbar;
pub mod playlists;
pub mod scanner;
pub mod taste;

pub use cover::extract_cover_bytes;
pub use db::{LibraryDb, make_track_uid};
pub use duplicates::{DuplicateGroup, DuplicateReport, find_duplicates, normalize_key_part};
pub use enrich::{EnrichResult, EnrichUpdate, apply_enrichment_tags};
pub use error::{LibraryError, Result};
pub use model::{
    AlbumSummary, ArtistSummary, FormatCount, LibraryStats, PlaybackEvent, Playlist, ScanReport,
    TasteExport, Track, TrackInput, TrackReaction,
};
pub use moodbar::{MOODBAR_BYTES, MOODBAR_SAMPLES, Moodbar, find_sidecar_moodbar};
pub use playlists::{
    ImportedPlaylist, SuggestedPlaylist, export_playlist_m3u8, import_json_playlist,
    import_playlist_file, suggest_playlists,
};
pub use scanner::{SUPPORTED_EXTENSIONS, is_supported_audio, scan_directory};
pub use taste::{
    AffinityEntry, MoodFeatures, TasteProfile, build_taste_profile, current_unix_secs,
    event_weight, hour_bucket_from_unix, hour_bucket_label, is_track_disliked, score_track,
    suggest_smart_mixes, track_uid_for_track,
};
