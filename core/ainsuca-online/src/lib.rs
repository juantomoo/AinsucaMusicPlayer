pub mod deezer;
pub mod http;
pub mod lyrics;
pub mod metadata;
pub mod musicbrainz;
pub mod musicmp3;
pub mod plugins;
pub mod radio;
pub mod region;
pub mod resolver;
pub mod soundcloud;
pub mod streaming;
pub mod updater;
pub mod ytmusic;

pub use deezer::{
    ArtistDetail, CatalogAlbum, CatalogArtist, CatalogPlaylist, CatalogTrack, PlaylistDetail,
    UniversalCatalog, fetch_deezer_album_tracks, fetch_deezer_artist_detail, fetch_deezer_charts,
    fetch_deezer_personalized, fetch_deezer_playlist, norm_catalog_key, parse_deezer_playlist_id,
    search_deezer_universal,
};
pub use http::{
    OnlineError, Result, download_bytes, download_file_with_headers, download_file_with_progress,
    is_http_url,
};
pub use lyrics::{
    LyricCue, LyricsResult, fetch_lrclib_candidates, fetch_lrclib_lyrics,
    fetch_lrclib_lyrics_with_duration, format_lrc, lyrics_from_raw_text, parse_lrc,
};
pub use metadata::{
    DiscoverySuggestions, RichMediaInfo, SuggestedAlbum, SuggestedArtist, SuggestedTrack,
    fetch_discovery_suggestions, fetch_rich_media_info,
};
pub use musicbrainz::{
    RecordingMatch, fetch_cover_art_archive, fetch_itunes_cover, search_musicbrainz_recording,
};
pub use musicmp3::{
    LISTEN_MP3_REFERER, LISTEN_MP3_UA, MUSICMP3_CATEGORIES, MusicMp3Category, ReleaseCategory,
    classify_streaming_item, extract_item_year, fetch_musicmp3_album_tracks,
    fetch_musicmp3_catalog, fetch_musicmp3_catalog_full,
};
pub use plugins::{
    PluginManifest, PluginStatus, builtin_plugins, default_plugins_dir, find_binary,
    install_plugin_manifest_in, is_plugin_active, list_plugins, list_plugins_in,
    remove_plugin_manifest_in, set_plugin_enabled, set_plugin_enabled_in,
};
pub use radio::{
    RADIO_CATEGORIES, RadioCategory, RadioStation, fetch_radio_browser, fetch_somafm_channels,
};
pub use resolver::{resolve_streaming_audio, resolve_streaming_audio_with_trace};
pub use soundcloud::{resolve_soundcloud_stream, search_soundcloud_tracks};
pub use streaming::{
    ArchiveCategory, AudiusGenre, StreamingItem, StreamingKind, StreamingSource,
    fetch_archive_albums, fetch_archive_tracks, fetch_audius_tracks, fetch_hearthis_tracks,
};
pub use updater::{
    CURRENT_VERSION, DEFAULT_GITHUB_REPO, UpdateInfo, apply_linux_update, check_latest_release,
    is_newer_version,
};
pub use ytmusic::{fetch_ytdlp_playlist, resolve_ytdlp_stream, search_ytmusic};
