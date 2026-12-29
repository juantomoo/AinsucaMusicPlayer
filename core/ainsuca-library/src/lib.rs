pub mod db;
pub mod error;
pub mod model;
pub mod moodbar;
pub mod scanner;

pub use db::LibraryDb;
pub use error::{LibraryError, Result};
pub use model::{FormatCount, LibraryStats, Playlist, ScanReport, Track, TrackInput};
pub use moodbar::{MOODBAR_BYTES, MOODBAR_SAMPLES, Moodbar, find_sidecar_moodbar};
pub use scanner::{SUPPORTED_EXTENSIONS, is_supported_audio, scan_directory};
