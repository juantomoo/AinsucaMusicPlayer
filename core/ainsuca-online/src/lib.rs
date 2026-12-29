pub mod http;
pub mod radio;
pub mod streaming;

pub use http::{OnlineError, Result, download_bytes};
pub use radio::{
    RADIO_CATEGORIES, RadioCategory, RadioStation, fetch_radio_browser, fetch_somafm_channels,
};
pub use streaming::{
    ArchiveCategory, AudiusGenre, StreamingItem, StreamingKind, StreamingSource,
    fetch_archive_albums, fetch_archive_tracks, fetch_audius_tracks, fetch_hearthis_tracks,
};
