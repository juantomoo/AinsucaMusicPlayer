pub mod http;
pub mod lyrics;
pub mod metadata;
pub mod musicmp3;
pub mod radio;
pub mod streaming;

pub use http::{OnlineError, Result, download_bytes, download_file_with_headers, is_http_url};
pub use lyrics::{
    LyricCue, LyricsResult, fetch_lrclib_candidates, fetch_lrclib_lyrics,
    fetch_lrclib_lyrics_with_duration, format_lrc, lyrics_from_raw_text, parse_lrc,
};
pub use metadata::{
    DiscoverySuggestions, RichMediaInfo, SuggestedAlbum, SuggestedArtist, SuggestedTrack,
    fetch_discovery_suggestions, fetch_rich_media_info,
};
pub use musicmp3::{
    LISTEN_MP3_REFERER, LISTEN_MP3_UA, MUSICMP3_CATEGORIES, MusicMp3Category,
    fetch_musicmp3_album_tracks, fetch_musicmp3_catalog,
};
pub use radio::{
    RADIO_CATEGORIES, RadioCategory, RadioStation, fetch_radio_browser, fetch_somafm_channels,
};
pub use streaming::{
    ArchiveCategory, AudiusGenre, StreamingItem, StreamingKind, StreamingSource,
    fetch_archive_albums, fetch_archive_tracks, fetch_audius_tracks, fetch_hearthis_tracks,
};
