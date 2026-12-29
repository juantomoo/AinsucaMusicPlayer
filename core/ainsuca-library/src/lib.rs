pub mod cover;
pub mod db;
pub mod duplicates;
pub mod error;
pub mod model;
pub mod moodbar;
pub mod playlists;
pub mod scanner;

pub use cover::extract_cover_bytes;
pub use db::LibraryDb;
pub use duplicates::{DuplicateGroup, DuplicateReport, find_duplicates, normalize_key_part};
pub use error::{LibraryError, Result};
pub use model::{
    AlbumSummary, ArtistSummary, FormatCount, LibraryStats, Playlist, ScanReport, Track, TrackInput,
};
pub use moodbar::{MOODBAR_BYTES, MOODBAR_SAMPLES, Moodbar, find_sidecar_moodbar};
pub use playlists::{
    ImportedPlaylist, SuggestedPlaylist, export_playlist_m3u8, import_playlist_file,
    suggest_playlists,
};
pub use scanner::{SUPPORTED_EXTENSIONS, is_supported_audio, scan_directory};
