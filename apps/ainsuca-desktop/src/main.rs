#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod covers;
mod devtools;
mod downloads;
mod explore;
mod i18n;
mod icons;
mod ipc;
mod logger;
mod lyrics_layout;
mod mpris;
mod panels;
mod settings;
mod theme;
mod ui_types;
mod widgets;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;

use ainsuca_audio::{
    EQ_BAND_COUNT, EngineCommand, EngineHandle, PlayItem, PlaybackSnapshot, PlaybackState,
    measure_file_loudness,
};
use ainsuca_library::{
    AlbumSummary, ArtistSummary, DuplicateReport, LibraryDb, LibraryStats, Moodbar, PlaybackEvent,
    Playlist, SuggestedPlaylist, TasteProfile, Track, TrackReaction, build_taste_profile,
    current_unix_secs, event_weight, export_playlist_m3u8, find_duplicates, hour_bucket_from_unix,
    import_playlist_file, make_track_uid, normalize_key_part, scan_directory, suggest_smart_mixes,
};
#[cfg(not(windows))]
use ainsuca_online::apply_linux_update;
use ainsuca_online::{
    ArchiveCategory, ArtistDetail, AudiusGenre, CURRENT_VERSION, CatalogAlbum, CatalogTrack,
    DEFAULT_GITHUB_REPO, DiscoverySuggestions, LyricsResult, MUSICMP3_CATEGORIES, MusicMp3Category,
    PlaylistDetail, PluginStatus, RADIO_CATEGORIES, RadioCategory, RadioStation, ReleaseCategory,
    RichMediaInfo, StreamingItem, StreamingKind, StreamingSource, UniversalCatalog, UpdateInfo,
    check_latest_release, classify_streaming_item, download_file_with_progress,
    extract_item_year, fetch_archive_albums, fetch_archive_tracks, fetch_audius_tracks,
    fetch_deezer_album_tracks, fetch_deezer_artist_detail, fetch_deezer_personalized,
    fetch_deezer_playlist, fetch_discovery_suggestions, fetch_hearthis_tracks,
    fetch_lrclib_candidates, fetch_lrclib_lyrics_with_duration, fetch_musicmp3_album_tracks,
    fetch_musicmp3_catalog_full, fetch_radio_browser, fetch_rich_media_info, format_lrc,
    is_http_url, is_plugin_active, list_plugins, lyrics_from_raw_text, norm_catalog_key,
    resolve_soundcloud_stream, resolve_streaming_audio, resolve_streaming_audio_with_trace,
    resolve_ytdlp_stream, search_deezer_universal, search_soundcloud_tracks, search_ytmusic,
    set_plugin_enabled,
};
use ainsuca_queue::{PlayQueue, RepeatMode};
use iced::widget::{
    button, canvas, column, container, image as img_widget, operation, responsive, row,
    scrollable, slider, space, stack, text, text_editor, text_input,
};
use iced::{
    Alignment, Color, ContentFit, Element, Length, Size, Subscription, Task, keyboard, time,
    window,
};

use covers::CoverCache;
use downloads::{
    DownloadEntry, DownloadProgress, DownloadStatus, MAX_CONCURRENT_DOWNLOADS,
    album_folder_for_item, import_file_into_library,
};
use icons::{Icon, icon};
use ipc::{ExternalCmd, IpcServer, spawn_ipc_server};
use mpris::{MprisHandle, MprisSnapshot};
use settings::{AccentPreset, CardStyle, CornerRadius, ThemePreset, UiSettings};
use ui_types::{
    AlbumFilter, AlbumSort, ArtistSort, QueueTab, RadioSort, StreamFilter, StreamSort,
    TrackFilter, TrackSort, sanitize_filename,
};
use widgets::{
    AudioVisualizer, MoodbarSeekBar, ObsidianBackdrop, PlaceholderCover, ainsuca_logo_svg,
    ainsuca_mark_svg, ainsuca_wordmark_svg, tip,
};
use iced::widget::tooltip::Position as TipPos;
use i18n::{LangPref, t};

const EQ_LABELS: [&str; EQ_BAND_COUNT] = [
    "31", "62", "125", "250", "500", "1k", "2k", "4k", "8k", "16k",
];

// Carga continua al hacer scroll (sin botones de página ni tope artificial).
const INITIAL_ALBUMS_SHOWN: usize = 48;
const ALBUMS_SCROLL_STEP: usize = 48;
const INITIAL_TRACKS_SHOWN: usize = 120;
const TRACKS_SCROLL_STEP: usize = 120;

const AUDIUS_GENRES: [AudiusGenre; 8] = [
    AudiusGenre::All,
    AudiusGenre::Electronic,
    AudiusGenre::Rock,
    AudiusGenre::Ambient,
    AudiusGenre::Alternative,
    AudiusGenre::Jazz,
    AudiusGenre::HipHop,
    AudiusGenre::Latin,
];

const ARCHIVE_CATS: [ArchiveCategory; 3] = [
    ArchiveCategory::Netlabels,
    ArchiveCategory::Concerts,
    ArchiveCategory::Spanish,
];

struct EqPreset {
    name: &'static str,
    gains: [f32; EQ_BAND_COUNT],
}

const EQ_PRESETS: [EqPreset; 5] = [
    EqPreset {
        name: "Plano",
        gains: [0.0; EQ_BAND_COUNT],
    },
    EqPreset {
        name: "Rock",
        gains: [4.0, 3.0, 1.5, -1.0, -1.5, 0.0, 2.0, 3.5, 4.0, 3.0],
    },
    EqPreset {
        name: "Graves",
        gains: [6.0, 5.0, 3.5, 1.5, 0.0, 0.0, 0.0, 0.5, 1.0, 1.0],
    },
    EqPreset {
        name: "Vocal",
        gains: [-2.0, -1.5, 0.0, 2.0, 4.0, 4.0, 3.0, 1.0, 0.0, -1.0],
    },
    EqPreset {
        name: "Electrónica",
        gains: [5.0, 4.0, 2.0, 0.0, -1.5, 0.5, 2.0, 3.5, 4.5, 4.0],
    },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    Home,
    NowPlaying,
    Albums,
    Tracks,
    Artists,
    Radio,
    Streaming,
    Queue,
    Eq,
    Duplicates,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StageMode {
    Cover,
    Visuals,
    Lyrics,
}

#[derive(Debug, Clone)]
struct NowPlayingMeta {
    title: String,
    artist: String,
    album: String,
    subtitle: String,
    badge: String,
    cover_key: Option<String>,
    cover_fallback: String,
    art_url: Option<String>,
    is_live: bool,
    is_remote: bool,
}

#[derive(Debug, Clone)]
pub(crate) enum PendingCatalogDownload {
    Track(CatalogTrack),
    Album(CatalogAlbum),
    Tracks {
        label: String,
        tracks: Vec<CatalogTrack>,
    },
}

#[derive(Debug, Clone)]
enum StreamQueueEntry {
    Direct(StreamingItem),
    Catalog(CatalogTrack),
}

enum BgEvent {
    ScanDone {
        added: u64,
        skipped: u64,
        elapsed_ms: u128,
        error: Option<String>,
    },
    RgProgress {
        done: usize,
        total: usize,
        saved: usize,
    },
    RgDone {
        saved: usize,
        total: usize,
        errors: usize,
        canceled: bool,
    },
    RadioLoaded {
        req_id: u64,
        result: Result<Vec<RadioStation>, String>,
    },
    StreamingLoaded {
        req_id: u64,
        result: Result<Vec<StreamingItem>, String>,
    },
    RemoteAlbumLoaded {
        req_id: u64,
        album: StreamingItem,
        result: Result<Vec<StreamingItem>, String>,
    },
    LyricsLoaded {
        req_id: u64,
        result: Result<LyricsResult, String>,
    },
    LyricsCandidatesLoaded {
        req_id: u64,
        result: Result<Vec<LyricsResult>, String>,
    },
    RichInfoLoaded {
        req_id: u64,
        info: RichMediaInfo,
    },
    DiscoveryLoaded {
        req_id: u64,
        data: DiscoverySuggestions,
    },
    SuggestedPlaylistsReady {
        req_id: u64,
        items: Vec<SuggestedPlaylist>,
    },
    DuplicatesReady {
        req_id: u64,
        report: DuplicateReport,
    },
    DownloadFinished {
        id: u64,
        dest: String,
        bytes: u64,
        indexed: bool,
        index_error: Option<String>,
        cancelled: bool,
        error: Option<String>,
    },
    DownloadImported {
        id: u64,
        result: Result<PathBuf, String>,
    },
    BatchAlbumTracksResolved {
        tracks: Vec<StreamingItem>,
        albums_resolved: usize,
        albums_failed: usize,
        organize_in_library: bool,
    },
    CatalogLoaded {
        req_id: u64,
        seeds: Vec<String>,
        result: Result<UniversalCatalog, String>,
    },
    CatalogTracksResolved {
        tracks: Vec<StreamingItem>,
        failed: usize,
        organize_in_library: bool,
    },
    UpdateCheckFinished {
        result: Result<UpdateInfo, String>,
    },
    UpdateInstallFinished {
        version: String,
        result: Result<PathBuf, String>,
    },
    CatalogArtistLoaded {
        req_id: u64,
        result: Result<ArtistDetail, String>,
    },
    CatalogAlbumLoaded {
        req_id: u64,
        result: Result<(CatalogAlbum, Vec<CatalogTrack>), String>,
    },
    CatalogPlaylistLoaded {
        req_id: u64,
        result: Result<PlaylistDetail, String>,
    },
    ResolvedAudioReady {
        title: String,
        artist: String,
        duration_hint_ms: Option<u64>,
        artwork_hint_url: Option<String>,
        album_hint: Option<String>,
        trace: Vec<String>,
        result: Result<StreamingItem, String>,
    },
}

#[derive(Debug, Clone)]
enum Message {
    Tick,
    Navigate(Page),
    OpenNowPlaying,
    OpenLyrics,
    SetStageMode(StageMode),
    SeekMs(u64),
    SearchChanged(String),
    SubmitSearch,
    AlbumsScrolled(scrollable::Viewport),
    TracksScrolled(scrollable::Viewport),
    OpenAlbum { album: String, artist: String },
    CloseAlbum,
    PlayAlbum,
    EnqueueAlbum,
    CycleHero,
    PlayHero,
    EnqueueHero,
    SelectArtist(String),
    PlayArtistAll,
    PlayTrackFromList(usize),
    PlayTrack(Track),
    EnqueueTrack(Track),
    PlayNextTrack(Track),
    JumpQueue(usize),
    RemoveQueue(usize),
    MoveQueueUp(usize),
    MoveQueueDown(usize),
    ClearQueue,
    UndoQueue,
    RedoQueue,
    SelectRadioCategory(RadioCategory),
    ReloadRadio,
    PlayRadio(RadioStation),
    SelectStreamingSource(StreamingSource),
    SelectMusicMp3Category(Option<MusicMp3Category>),
    SelectAudiusGenre(AudiusGenre),
    SelectArchiveCategory(ArchiveCategory),
    ReloadStreaming,
    OpenStreamingItem(StreamingItem),
    CloseRemoteAlbum,
    TogglePlayPause,
    NextTrack,
    PrevTrack,
    SeekRatio(f32),
    VolumeChanged(f32),
    ToggleMute,
    ToggleShuffle,
    CycleRepeat,
    ToggleReplayGain,
    PreampChanged(f32),
    EqBandChanged(usize, f32),
    ApplyEqPreset(usize),
    ScanPathChanged(String),
    AddMusicDir,
    RemoveMusicDir(usize),
    StartScan,
    StartReplayGain,
    CancelReplayGain,
    RefreshDuplicates,
    RetryLyrics,
    ToggleLyricsSearch,
    LyricsSearchChanged(String),
    SubmitLyricsSearch,
    PickLyricsCandidate(LyricsResult),
    ToggleLyricsEdit,
    LyricsEditorAction(text_editor::Action),
    StampLyricTime,
    SaveLyrics,
    ResetSavedLyrics,
    ConfirmResetSavedLyrics,
    CancelResetLyrics,
    AdjustLyricsOffset(i64),
    ToggleInfoDrawer,
    RetryRichInfo,
    WindowResized(Size),
    LyricsScrolled(scrollable::Viewport),
    // Apariencia, idioma y rutas
    SetLanguage(LangPref),
    SetThemePreset(ThemePreset),
    SetAccentPreset(AccentPreset),
    SetCardStyle(CardStyle),
    SetCornerRadius(CornerRadius),
    SetFontScale(f32),
    SetBackdropDarkness(f32),
    SetHaloIntensity(f32),
    ToggleBackdropEnabled,
    ResetAppearance,
    DownloadsPathChanged(String),
    // Filtros y ordenamiento
    SetAlbumSort(AlbumSort),
    SetAlbumFilter(AlbumFilter),
    SetTrackSort(TrackSort),
    SetTrackFilter(TrackFilter),
    SetArtistSort(ArtistSort),
    SetRadioSort(RadioSort),
    SetStreamFilter(StreamFilter),
    SetStreamSort(StreamSort),
    // Playlists y sugerencias
    SetQueueTab(QueueTab),
    NewPlaylistNameChanged(String),
    QueueSaveNameChanged(String),
    PickerPlaylistNameChanged(String),
    CreatePlaylist,
    SaveQueueAsPlaylist,
    SelectPlaylist(i64),
    RenamePlaylistInputChanged(String),
    RenameSelectedPlaylist,
    RequestDeletePlaylist(i64),
    CancelDeletePlaylist,
    DeleteSelectedPlaylist,
    PlaySelectedPlaylist,
    EnqueueSelectedPlaylist,
    PlayPlaylistFrom(usize),
    MovePlaylistTrackUp(usize),
    MovePlaylistTrackDown(usize),
    RemovePlaylistTrack(usize),
    PlaylistAddQueryChanged(String),
    AddTrackToSelectedPlaylist(i64),
    PlaylistImportPathChanged(String),
    ImportPlaylistFile,
    PlaylistExportPathChanged(String),
    ExportSelectedPlaylist,
    OpenPlaylistPicker(Track),
    ClosePlaylistPicker,
    PickPlaylistForTrack(i64),
    CreatePlaylistWithPickedTrack,
    RefreshSuggestedPlaylists,
    PlaySuggestedPlaylist(usize),
    EnqueueSuggestedPlaylist(usize),
    SaveSuggestedPlaylist(usize),
    // Descubrimiento modesto desde streaming
    ToggleDiscovery,
    RefreshDiscovery,
    SearchInStreaming(String),
    // Descarga de canciones desde streaming (cola con progreso, álbum completo y lote)
    OpenDownloadModal(StreamingItem),
    OpenBatchDownloadModal(Vec<StreamingItem>),
    CloseDownloadModal,
    ConfirmDownload { organize_in_library: bool },
    ToggleStreamSelectMode,
    ToggleSelectStreamItem(String),
    SelectAllVisibleStreamItems,
    ClearStreamSelection,
    DownloadSelectedStreamItems,
    OpenDownloadsQueue,
    CancelDownload(u64),
    RetryDownload(u64),
    RemoveDownload(u64),
    ClearFinishedDownloads,
    RetryFailedDownloads,
    PlayDownloadedTrack(u64),
    ImportDownloadToLibrary(u64),
    // Reacciones (Favorito, Me gusta, No me gusta), perfil de gustos y Modo fiesta
    ReactCurrent(&'static str),
    ClearReaction(String),
    PlayReactionTrack(TrackReaction),
    RequestDeleteDisliked(String),
    CancelDeleteDisliked,
    ConfirmDeleteDisliked(String),
    ToggleSkipOnDislike,
    TogglePartyModeMix,
    ToggleSelectedPlaylistPartyMode,
    ExportTasteProfile,
    RefreshTaste,
    // Plugins opcionales
    TogglePlugin { id: String, enabled: bool },
    // Explorador universal Deezer / SoundCloud / YouTube Music
    OpenCatalogExplore,
    OpenSoundCloudMode,
    OpenYtMusicMode,
    OpenCatalogArtist(u64),
    OpenCatalogAlbum(u64),
    OpenCatalogPlaylist(u64),
    CloseCatalogDetail,
    PlayCatalogTrackInList {
        tracks: Vec<CatalogTrack>,
        index: usize,
    },
    PlayRemoteTrackInList {
        tracks: Vec<StreamingItem>,
        index: usize,
    },
    CopyDebugReport,
    OpenLogFile,
    ReportIssue,
    ClearDebugLogs,
    OpenCatalogTrackDownloadModal(CatalogTrack),
    OpenCatalogAlbumDownloadModal(CatalogAlbum),
    OpenCatalogTracksDownloadModal {
        label: String,
        tracks: Vec<CatalogTrack>,
    },
    CheckForUpdates,
    InstallUpdate,
    DismissSplash,
    ScreenshotCaptured(window::Screenshot),
    KeyPressed(keyboard::Key, keyboard::Modifiers),
}

struct AinsucaApp {
    db_path: PathBuf,
    db: LibraryDb,
    engine: EngineHandle,
    queue: PlayQueue<Track>,
    covers: CoverCache,
    snap: PlaybackSnapshot,
    now_playing: Option<NowPlayingMeta>,
    stage_mode: StageMode,
    prev_page: Page,
    pulse_phase: f32,

    // Letras sincronizadas (LRCLIB + SQLite local + editor)
    lyrics_req_id: u64,
    lyrics_track_sig: String,
    lyrics_loading: bool,
    lyrics_error: Option<String>,
    lyrics_data: Option<LyricsResult>,
    lyrics_scroll_id: iced::widget::Id,
    last_active_lyric_idx: Option<usize>,
    lyrics_offset_ms: i64,
    lyrics_source_label: String,
    lyrics_is_saved: bool,
    lyrics_search_open: bool,
    lyrics_search_query: String,
    lyrics_candidates: Vec<LyricsResult>,
    lyrics_candidates_loading: bool,
    lyrics_candidates_req_id: u64,
    lyrics_candidates_error: Option<String>,
    lyrics_editing: bool,
    lyrics_editor_content: text_editor::Content,
    lyrics_viewport_h: f32,
    last_auto_scroll_y: f32,
    lyrics_manual_hold_ticks: u32,
    ignore_scroll_ticks: u8,
    confirm_reset_lyrics: bool,
    window_size: Size,

    // Personalización visual y rutas
    ui_settings: UiSettings,

    // Fondos ambientales e información enriquecida (Deezer + Wikipedia)
    rich_info: Option<RichMediaInfo>,
    rich_info_req_id: u64,
    rich_info_sig: String,
    rich_info_loading: bool,
    show_info_drawer: bool,
    preferred_backdrop_key: Option<String>,
    fallback_backdrop_key: Option<String>,

    // Filtros y ordenamiento
    album_sort: AlbumSort,
    album_filter: AlbumFilter,
    track_sort: TrackSort,
    track_filter: TrackFilter,
    artist_sort: ArtistSort,
    radio_sort: RadioSort,
    stream_filter: StreamFilter,
    stream_sort: StreamSort,

    // Playlists y sugerencias algorítmicas
    queue_tab: QueueTab,
    playlists: Vec<Playlist>,
    selected_playlist_id: Option<i64>,
    selected_playlist_tracks: Vec<Track>,
    new_playlist_name: String,
    queue_save_name: String,
    picker_playlist_name: String,
    rename_playlist_input: String,
    confirm_delete_playlist: Option<i64>,
    playlist_add_query: String,
    playlist_add_results: Vec<Track>,
    playlist_import_path: String,
    playlist_export_path: String,
    playlist_picker_track: Option<Track>,
    suggested_playlists: Vec<SuggestedPlaylist>,
    suggested_req_id: u64,
    duplicates_req_id: u64,

    // Descubrimiento desde streaming (modesto y ocultable)
    show_discovery: bool,
    discovery: Option<DiscoverySuggestions>,
    discovery_loading: bool,
    discovery_req_id: u64,

    // Descarga de streaming (cola visible con progreso e importación)
    current_streaming_item: Option<StreamingItem>,
    download_modal_items: Vec<StreamingItem>,
    pending_catalog_download: Option<PendingCatalogDownload>,
    stream_select_mode: bool,
    selected_stream_ids: HashSet<String>,
    downloads: Vec<DownloadEntry>,
    download_seq: u64,
    playing_remote: bool,
    last_error_seen: Option<String>,
    toast_ticks: u32,
    settings_dirty_ticks: u32,
    search_dirty_ticks: u32,

    page: Page,
    search_query: String,
    search_id: iced::widget::Id,
    stats: LibraryStats,

    albums: Vec<AlbumSummary>,
    albums_visible: usize,
    selected_album: Option<(AlbumSummary, Vec<Track>)>,
    hero_index: usize,
    featured_tracks: Vec<Track>,

    tracks: Vec<Track>,
    tracks_visible: usize,

    artists: Vec<ArtistSummary>,
    selected_artist: Option<String>,
    artist_tracks: Vec<Track>,

    duplicates: Option<DuplicateReport>,

    // Radio (Radio Browser + SomaFM)
    radio_category: RadioCategory,
    radio_query: String,
    radio_stations_raw: Vec<RadioStation>,
    radio_stations: Vec<RadioStation>,
    radio_loading: bool,
    radio_error: Option<String>,
    radio_req_id: u64,
    radio_loaded_once: bool,

    // Streaming (MusicMP3 principal + Audius + HearThis + Archive.org)
    streaming_source: StreamingSource,
    musicmp3_cat: Option<MusicMp3Category>,
    audius_genre: AudiusGenre,
    archive_cat: ArchiveCategory,
    streaming_query: String,
    streaming_items_raw: Vec<StreamingItem>,
    streaming_items: Vec<StreamingItem>,
    streaming_loading: bool,
    streaming_error: Option<String>,
    streaming_req_id: u64,
    streaming_loaded_once: bool,
    selected_remote_album: Option<(StreamingItem, Vec<StreamingItem>)>,
    remote_album_loading: bool,
    remote_album_req_id: u64,

    current_mood: Option<Moodbar>,
    last_transitions: u64,
    last_eos: u64,

    volume: f32,
    muted: bool,
    pre_mute_volume: f32,
    rg_enabled: bool,
    preamp_db: f32,
    eq_gains: [f32; EQ_BAND_COUNT],
    eq_preset_name: &'static str,

    scan_path_input: String,
    pending_restore_seek_ms: Option<u64>,
    scanning: bool,
    rg_running: bool,
    rg_done: usize,
    rg_total: usize,
    rg_saved: usize,
    rg_cancel: Option<Arc<AtomicBool>>,
    bg_rx: Option<mpsc::Receiver<BgEvent>>,
    bg_tx: mpsc::Sender<BgEvent>,
    ext_rx: mpsc::Receiver<ExternalCmd>,
    mpris: Option<MprisHandle>,
    _ipc: Option<IpcServer>,
    mpris_track_seq: u64,

    toast: String,
    // Reacciones, perfil propio de gustos, plugins y explorador de catálogo
    reactions_map: HashMap<String, TrackReaction>,
    taste_profile: TasteProfile,
    confirm_delete_disliked_uid: Option<String>,
    plugins_list: Vec<PluginStatus>,
    extra_stream_mode: u8, // 0 = normal StreamingSource, 1 = Explorar (principal), 2 = Comunitario, 3 = Extractor externo
    stream_queue: Vec<StreamQueueEntry>,
    stream_queue_idx: usize,
    stream_resolving: bool,
    stream_resolve_seq: u64,
    catalog_data: Option<UniversalCatalog>,
    catalog_rec_seeds: Vec<String>,
    catalog_artist_detail: Option<ArtistDetail>,
    catalog_album_detail: Option<(CatalogAlbum, Vec<CatalogTrack>)>,
    catalog_playlist_detail: Option<PlaylistDetail>,
    catalog_loading: bool,
    catalog_error: Option<String>,
    catalog_req_id: u64,
    update_checking: bool,
    update_installing: bool,
    update_info: Option<UpdateInfo>,
    update_status_msg: String,
    splash_ticks: u16,
    devtools: devtools::DevToolsState,
}

fn default_db_path() -> PathBuf {
    #[cfg(windows)]
    {
        if let Ok(local) = std::env::var("LOCALAPPDATA")
            && !local.is_empty()
        {
            return PathBuf::from(local).join("Ainsuca").join("library.db");
        }
    }
    if let Ok(xdg) = std::env::var("XDG_DATA_HOME")
        && !xdg.is_empty()
    {
        return PathBuf::from(xdg).join("ainsuca").join("library.db");
    }
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home).join(".local/share/ainsuca/library.db");
    }
    PathBuf::from("ainsuca-library.db")
}

fn open_with_system(target: &str) {
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", target])
            .spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(target).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = std::process::Command::new("xdg-open").arg(target).spawn();
    }
}

fn track_to_play_item(t: &Track) -> PlayItem {
    PlayItem {
        path: PathBuf::from(&t.path),
        rg_gain_db: t.rg_track_gain_db,
        rg_peak: t.rg_track_peak,
        is_live: false,
        referer: None,
        user_agent: None,
        duration_hint_ms: Some(t.duration_ms),
    }
}

fn track_count_label(n: u64) -> String {
    if n == 1 {
        "1 pista".into()
    } else {
        format!("{n} pistas")
    }
}

fn format_ms(ms: u64) -> String {
    let total_secs = ms / 1000;
    format!("{}:{:02}", total_secs / 60, total_secs % 60)
}

fn format_hours(ms: u64) -> String {
    let hours = ms / 3_600_000;
    let mins = (ms % 3_600_000) / 60_000;
    if hours > 0 {
        format!("{hours} h {mins:02} min")
    } else {
        format!("{mins} min")
    }
}

fn truncate(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

fn lyrics_track_key(artist: &str, title: &str) -> String {
    format!(
        "{}::{}",
        normalize_key_part(artist),
        normalize_key_part(title)
    )
}

fn format_lrc_timestamp(ms: u64) -> String {
    let mins = ms / 60_000;
    let secs = (ms % 60_000) / 1_000;
    let centis = (ms % 1_000) / 10;
    format!("[{mins:02}:{secs:02}.{centis:02}]")
}

fn strip_leading_lrc_tags(line: &str) -> &str {
    let mut rest = line.trim_start();
    while let Some(after_open) = rest.strip_prefix('[') {
        let Some((tag, after)) = after_open.split_once(']') else {
            break;
        };
        let is_ts = tag
            .split_once(':')
            .is_some_and(|(m, s)| {
                !m.is_empty()
                    && m.chars().all(|c| c.is_ascii_digit())
                    && !s.is_empty()
                    && s.chars().all(|c| c.is_ascii_digit() || c == '.')
            });
        if is_ts {
            rest = after.trim_start();
        } else {
            break;
        }
    }
    rest
}

impl Drop for AinsucaApp {
    fn drop(&mut self) {
        if let Some(flag) = &self.rg_cancel {
            flag.store(true, Ordering::Relaxed);
        }
        self.flush_settings_and_session();
    }
}

impl AinsucaApp {
    fn boot() -> (Self, Task<Message>) {
        let db_path = default_db_path();
        let db = LibraryDb::open(&db_path).expect("no se pudo abrir la base de datos de Ainsuca");
        let ui_settings = UiSettings::load_from_db(&db);
        i18n::set_lang_pref(ui_settings.language);
        theme::apply_settings(&ui_settings);
        let engine = EngineHandle::spawn_pipewire();

        let saved_map = db.get_all_settings().unwrap_or_default();
        let volume = saved_map
            .get("session.volume")
            .and_then(|v| v.parse::<f32>().ok())
            .filter(|v| v.is_finite())
            .map(|v| v.clamp(0.0, 1.5))
            .unwrap_or(0.85_f32);
        let muted = saved_map
            .get("session.muted")
            .is_some_and(|v| v == "1" || v == "true");
        let rg_enabled = saved_map
            .get("session.rg_enabled")
            .map(|v| v != "0" && v != "false")
            .unwrap_or(true);
        let preamp_db = saved_map
            .get("session.preamp_db")
            .and_then(|v| v.parse::<f32>().ok())
            .filter(|v| v.is_finite())
            .map(|v| v.clamp(-12.0, 12.0))
            .unwrap_or(0.0);
        let mut eq_gains = [0.0_f32; EQ_BAND_COUNT];
        let mut eq_preset_name = "Plano";
        if let Some(raw_eq) = saved_map.get("session.eq_gains") {
            let parsed: Vec<f32> = raw_eq
                .split(',')
                .filter_map(|s| s.trim().parse::<f32>().ok())
                .filter(|v| v.is_finite())
                .map(|v| v.clamp(-12.0, 12.0))
                .collect();
            if parsed.len() == EQ_BAND_COUNT {
                eq_gains.copy_from_slice(&parsed);
                eq_preset_name = EQ_PRESETS
                    .iter()
                    .find(|p| p.gains.iter().zip(eq_gains.iter()).all(|(a, b)| (a - b).abs() < 0.01))
                    .map(|p| p.name)
                    .unwrap_or("Personalizado");
            }
        }
        let shuffle = saved_map
            .get("session.shuffle")
            .is_some_and(|v| v == "1" || v == "true");
        let repeat_mode = match saved_map.get("session.repeat").map(String::as_str) {
            Some("all") => RepeatMode::All,
            Some("one") => RepeatMode::One,
            _ => RepeatMode::Off,
        };

        let mut queue = PlayQueue::with_random_seed();
        queue.set_shuffle(shuffle);
        queue.set_repeat_mode(repeat_mode);

        let effective_vol = if muted { 0.0 } else { volume };
        let _ = engine.send(EngineCommand::SetVolume(effective_vol));
        let _ = engine.send(EngineCommand::SetReplayGainEnabled(rg_enabled));
        let _ = engine.send(EngineCommand::SetPreampDb(preamp_db));
        let _ = engine.send(EngineCommand::SetEqGains(eq_gains));
        let (bg_tx, bg_rx) = mpsc::channel::<BgEvent>();
        let (ext_tx, ext_rx) = mpsc::channel::<ExternalCmd>();
        let mpris = MprisHandle::spawn(ext_tx.clone());
        let ipc_server = spawn_ipc_server(ext_tx);

        let stats = db.stats().unwrap_or(LibraryStats {
            total_tracks: 0,
            total_artists: 0,
            total_albums: 0,
            total_duration_ms: 0,
            total_size_bytes: 0,
            with_embedded_cover: 0,
            with_external_cover: 0,
            with_moodbar: 0,
            with_replaygain: 0,
            formats: Vec::new(),
        });

        let start_page = if stats.total_tracks > 0 {
            Page::Home
        } else {
            Page::Settings
        };

        let scan_init = String::new();
        let mut app = Self {
            db_path,
            db,
            engine,
            queue,
            covers: CoverCache::new(),
            snap: PlaybackSnapshot::default(),
            now_playing: None,
            stage_mode: StageMode::Cover,
            prev_page: start_page,
            pulse_phase: 0.0,
            lyrics_req_id: 0,
            lyrics_track_sig: String::new(),
            lyrics_loading: false,
            lyrics_error: None,
            lyrics_data: None,
            lyrics_scroll_id: iced::widget::Id::unique(),
            last_active_lyric_idx: None,
            lyrics_offset_ms: 0,
            lyrics_source_label: String::new(),
            lyrics_is_saved: false,
            lyrics_search_open: false,
            lyrics_search_query: String::new(),
            lyrics_candidates: Vec::new(),
            lyrics_candidates_loading: false,
            lyrics_candidates_req_id: 0,
            lyrics_candidates_error: None,
            lyrics_editing: false,
            lyrics_editor_content: text_editor::Content::new(),
            lyrics_viewport_h: 420.0,
            last_auto_scroll_y: 0.0,
            lyrics_manual_hold_ticks: 0,
            ignore_scroll_ticks: 0,
            confirm_reset_lyrics: false,
            window_size: Size::new(1280.0, 820.0),
            ui_settings,
            rich_info: None,
            rich_info_req_id: 0,
            rich_info_sig: String::new(),
            rich_info_loading: false,
            show_info_drawer: false,
            preferred_backdrop_key: None,
            fallback_backdrop_key: None,
            album_sort: AlbumSort::AlbumAsc,
            album_filter: AlbumFilter::All,
            track_sort: TrackSort::ArtistAsc,
            track_filter: TrackFilter::All,
            artist_sort: ArtistSort::NameAsc,
            radio_sort: RadioSort::Default,
            stream_filter: StreamFilter::All,
            stream_sort: StreamSort::Relevance,
            queue_tab: QueueTab::Queue,
            playlists: Vec::new(),
            selected_playlist_id: None,
            selected_playlist_tracks: Vec::new(),
            new_playlist_name: String::new(),
            queue_save_name: String::new(),
            picker_playlist_name: String::new(),
            rename_playlist_input: String::new(),
            confirm_delete_playlist: None,
            playlist_add_query: String::new(),
            playlist_add_results: Vec::new(),
            playlist_import_path: String::new(),
            playlist_export_path: String::new(),
            playlist_picker_track: None,
            suggested_playlists: Vec::new(),
            suggested_req_id: 0,
            duplicates_req_id: 0,
            show_discovery: false,
            discovery: None,
            discovery_loading: false,
            discovery_req_id: 0,
            current_streaming_item: None,
            download_modal_items: Vec::new(),
            pending_catalog_download: None,
            stream_select_mode: false,
            selected_stream_ids: HashSet::new(),
            downloads: Vec::new(),
            download_seq: 0,
            playing_remote: false,
            last_error_seen: None,
            toast_ticks: 0,
            settings_dirty_ticks: 0,
            search_dirty_ticks: 0,
            page: start_page,
            search_query: String::new(),
            search_id: iced::widget::Id::unique(),
            stats,
            albums: Vec::new(),
            albums_visible: INITIAL_ALBUMS_SHOWN,
            selected_album: None,
            hero_index: 0,
            featured_tracks: Vec::new(),
            tracks: Vec::new(),
            tracks_visible: INITIAL_TRACKS_SHOWN,
            artists: Vec::new(),
            selected_artist: None,
            artist_tracks: Vec::new(),
            duplicates: None,
            radio_category: RadioCategory::Colombia,
            radio_query: String::new(),
            radio_stations_raw: Vec::new(),
            radio_stations: Vec::new(),
            radio_loading: false,
            radio_error: None,
            radio_req_id: 0,
            radio_loaded_once: false,
            streaming_source: StreamingSource::MusicMp3,
            musicmp3_cat: None,
            audius_genre: AudiusGenre::All,
            archive_cat: ArchiveCategory::Netlabels,
            streaming_query: String::new(),
            streaming_items_raw: Vec::new(),
            streaming_items: Vec::new(),
            streaming_loading: false,
            streaming_error: None,
            streaming_req_id: 0,
            streaming_loaded_once: false,
            selected_remote_album: None,
            remote_album_loading: false,
            remote_album_req_id: 0,
            current_mood: None,
            last_transitions: 0,
            last_eos: 0,
            volume: effective_vol,
            muted,
            pre_mute_volume: volume.max(0.15),
            rg_enabled,
            preamp_db,
            eq_gains,
            eq_preset_name,
            scan_path_input: scan_init,
            pending_restore_seek_ms: None,
            scanning: false,
            rg_running: false,
            rg_done: 0,
            rg_total: 0,
            rg_saved: 0,
            rg_cancel: None,
            bg_rx: Some(bg_rx),
            bg_tx,
            ext_rx,
            mpris,
            _ipc: ipc_server,
            mpris_track_seq: 0,
            reactions_map: HashMap::new(),
            taste_profile: TasteProfile::default(),
            confirm_delete_disliked_uid: None,
            plugins_list: list_plugins(),
            extra_stream_mode: 1,
            stream_queue: Vec::new(),
            stream_queue_idx: 0,
            stream_resolving: false,
            stream_resolve_seq: 0,
            catalog_data: None,
            catalog_rec_seeds: Vec::new(),
            catalog_artist_detail: None,
            catalog_album_detail: None,
            catalog_playlist_detail: None,
            catalog_loading: false,
            catalog_error: None,
            catalog_req_id: 0,
            update_checking: false,
            update_installing: false,
            update_info: None,
            update_status_msg: String::new(),
            splash_ticks: 18,
            devtools: devtools::DevToolsState::default(),
            toast: String::new(),
        };

        app.reload_library_views(true);
        app.reload_taste_state();
        app.restore_saved_queue(&saved_map);
        app.reload_playlists(true);
        app.refresh_suggested_playlists();
        app.request_home_covers();
        (app, Task::none())
    }

    fn restore_saved_queue(&mut self, saved_map: &std::collections::HashMap<String, String>) {
        let Some(raw) = saved_map.get("session.queue") else {
            return;
        };
        let Ok(val) = serde_json::from_str::<serde_json::Value>(raw) else {
            return;
        };
        let pos_ms = val
            .get("position_ms")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0);
        if let Some(paths) = val.get("paths").and_then(serde_json::Value::as_array) {
            let wanted: Vec<String> = paths
                .iter()
                .filter_map(serde_json::Value::as_str)
                .map(ToString::to_string)
                .collect();
            if !wanted.is_empty()
                && let Ok(all) = self.db.list_tracks(None)
            {
                let by_path: std::collections::HashMap<&str, &Track> =
                    all.iter().map(|t| (t.path.as_str(), t)).collect();
                let restored: Vec<Track> = wanted
                    .iter()
                    .filter_map(|p| by_path.get(p.as_str()).copied().cloned())
                    .collect();
                if !restored.is_empty() {
                    let cur_path = val.get("current_path").and_then(serde_json::Value::as_str);
                    let cur_idx = cur_path
                        .and_then(|cp| restored.iter().position(|t| t.path == cp))
                        .unwrap_or(0);
                    let shuffle = self.queue.is_shuffle();
                    let repeat = self.queue.repeat_mode();
                    self.queue.clear();
                    self.queue.set_repeat_mode(repeat);
                    self.queue.extend(restored);
                    let _ = self.queue.jump_to(cur_idx.min(self.queue.len() - 1));
                    if shuffle {
                        self.queue.reshuffle();
                    }
                    if let Some(track) = self.queue.current().cloned() {
                        self.load_current_mood();
                        self.request_track_cover(&track);
                        self.request_backdrop_for_track(&track);
                        self.snap.duration_ms = Some(track.duration_ms);
                        self.snap.position_ms = pos_ms.min(track.duration_ms);
                        if self.snap.position_ms > 0 {
                            self.pending_restore_seek_ms = Some(self.snap.position_ms);
                        }
                        let rg_label = match (self.rg_enabled, track.rg_track_gain_db) {
                            (true, Some(g)) => format!("{} · RG {g:+.1} dB", track.format.to_uppercase()),
                            _ => track.format.to_uppercase(),
                        };
                        self.set_now_playing(NowPlayingMeta {
                            title: track.title.clone(),
                            artist: track.artist.clone(),
                            album: track.album.clone(),
                            subtitle: format!("{} · {}", track.artist, track.album),
                            badge: rg_label,
                            cover_key: Some(format!("alb:{}::{}", track.artist, track.album)),
                            cover_fallback: track.album.clone(),
                            art_url: None,
                            is_live: false,
                            is_remote: false,
                        });
                    }
                }
            }
        }
        if let Some(rem) = val.get("remote")
            && let Some(item_val) = rem.get("item")
            && let Ok(item) = serde_json::from_value::<StreamingItem>(item_val.clone())
        {
            self.playing_remote = true;
            self.current_streaming_item = Some(item.clone());
            self.snap.position_ms = pos_ms;
            self.snap.duration_ms = item.duration_ms;
            if pos_ms > 0 {
                self.pending_restore_seek_ms = Some(pos_ms);
            }
            let cover_key = format!("str:{}", item.id);
            if let Some(ref art) = item.artwork_url {
                self.covers.request_url(cover_key.clone(), art.clone());
                let bg_key = format!("bg:str:{}", item.id);
                self.covers.request_url_backdrop(bg_key.clone(), art.clone());
                self.fallback_backdrop_key = Some(bg_key);
            }
            self.set_now_playing(NowPlayingMeta {
                title: item.title.clone(),
                artist: item.artist.clone(),
                album: item.meta.clone(),
                subtitle: format!("{} · {}", item.artist, item.source),
                badge: item.source.to_uppercase(),
                cover_key: item.artwork_url.as_ref().map(|_| cover_key),
                cover_fallback: item.title.clone(),
                art_url: item.artwork_url.clone(),
                is_live: false,
                is_remote: true,
            });
        }
    }

    fn set_toast(&mut self, msg: impl Into<String>) {
        let m = msg.into();
        self.devtools.record("info", format!("toast: {m}"));
        self.toast = m;
        self.toast_ticks = 60;
    }

    fn flush_settings_and_session(&mut self) {
        self.settings_dirty_ticks = 0;
        self.ui_settings.save_to_db(&mut self.db);
        let repeat_str = match self.queue.repeat_mode() {
            RepeatMode::Off => "off",
            RepeatMode::All => "all",
            RepeatMode::One => "one",
        };
        let eq_csv = self
            .eq_gains
            .iter()
            .map(|v| format!("{v:.1}"))
            .collect::<Vec<_>>()
            .join(",");
        let queue_paths: Vec<String> = self
            .queue
            .ordered_items()
            .into_iter()
            .map(|t| t.path.clone())
            .collect();
        let current_path = self.queue.current().map(|t| t.path.clone());
        let remote_obj = if self.playing_remote {
            self.current_streaming_item.as_ref().map(|it| {
                serde_json::json!({
                    "item": it,
                })
            })
        } else {
            None
        };
        let queue_json = serde_json::json!({
            "paths": queue_paths,
            "current_path": current_path,
            "position_ms": self.snap.position_ms,
            "remote": remote_obj,
        })
        .to_string();
        let pairs: Vec<(&str, String)> = vec![
            (
                "session.volume",
                format!(
                    "{:.2}",
                    if self.muted {
                        self.pre_mute_volume
                    } else {
                        self.volume
                    }
                ),
            ),
            (
                "session.muted",
                if self.muted { "1" } else { "0" }.to_string(),
            ),
            (
                "session.rg_enabled",
                if self.rg_enabled { "1" } else { "0" }.to_string(),
            ),
            ("session.preamp_db", format!("{:.1}", self.preamp_db)),
            ("session.eq_gains", eq_csv),
            (
                "session.shuffle",
                if self.queue.is_shuffle() { "1" } else { "0" }.to_string(),
            ),
            ("session.repeat", repeat_str.to_string()),
            ("session.queue", queue_json),
        ];
        let _ = self.db.set_settings_batch(&pairs);
    }

    fn schedule_settings_save(&mut self) {
        self.settings_dirty_ticks = 6;
    }

    fn unique_playlist_name(&self, base: &str) -> String {
        let trimmed = base.trim();
        let candidate = if trimmed.is_empty() {
            "Playlist".to_string()
        } else {
            trimmed.to_string()
        };
        if !self
            .playlists
            .iter()
            .any(|p| p.name.eq_ignore_ascii_case(&candidate))
        {
            return candidate;
        }
        for n in 2..=9999 {
            let alt = format!("{candidate} ({n})");
            if !self
                .playlists
                .iter()
                .any(|p| p.name.eq_ignore_ascii_case(&alt))
            {
                return alt;
            }
        }
        format!("{candidate} ({})", self.playlists.len() + 1)
    }

    fn apply_radio_sort(&mut self) {
        self.radio_stations = self.radio_stations_raw.clone();
        match self.radio_sort {
            RadioSort::NameAsc => self
                .radio_stations
                .sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase())),
            RadioSort::BitrateDesc => self
                .radio_stations
                .sort_by(|a, b| b.bitrate_kbps.cmp(&a.bitrate_kbps)),
            RadioSort::Default => {}
        }
    }

    fn apply_stream_sort(&mut self) {
        self.streaming_items = self.streaming_items_raw.clone();
        match self.stream_sort {
            StreamSort::TitleAsc => self
                .streaming_items
                .sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase())),
            StreamSort::DurationDesc => self
                .streaming_items
                .sort_by(|a, b| b.duration_ms.unwrap_or(0).cmp(&a.duration_ms.unwrap_or(0))),
            StreamSort::YearDesc => self
                .streaming_items
                .sort_by(|a, b| extract_item_year(b).cmp(&extract_item_year(a))),
            StreamSort::YearAsc => self.streaming_items.sort_by(|a, b| {
                extract_item_year(a)
                    .unwrap_or(u16::MAX)
                    .cmp(&extract_item_year(b).unwrap_or(u16::MAX))
            }),
            StreamSort::Relevance => {}
        }
    }

    fn filtered_streaming_items(&self) -> Vec<&StreamingItem> {
        self.streaming_items
            .iter()
            .filter(|it| match self.stream_filter {
                StreamFilter::All => true,
                StreamFilter::Albums => {
                    classify_streaming_item(it) == ReleaseCategory::StudioAlbum
                }
                StreamFilter::SinglesEp => {
                    classify_streaming_item(it) == ReleaseCategory::SingleEp
                }
                StreamFilter::Compilations => {
                    classify_streaming_item(it) == ReleaseCategory::Compilation
                }
                StreamFilter::LiveRemix => matches!(
                    classify_streaming_item(it),
                    ReleaseCategory::Live | ReleaseCategory::Remix
                ),
                StreamFilter::Tracks => it.kind == StreamingKind::Track,
            })
            .collect()
    }

    fn reload_playlists(&mut self, sync_rename_input: bool) {
        self.playlists = self.db.list_playlists().unwrap_or_default();
        if let Some(pid) = self.selected_playlist_id {
            if let Some(pl) = self.playlists.iter().find(|p| p.id == pid) {
                self.selected_playlist_tracks =
                    self.db.get_playlist_tracks(pid).unwrap_or_default();
                if sync_rename_input {
                    self.rename_playlist_input = pl.name.clone();
                }
                if self.playlist_export_path.is_empty() {
                    self.playlist_export_path = self.default_export_path(&pl.name);
                }
            } else {
                self.selected_playlist_id = None;
                self.selected_playlist_tracks.clear();
                self.rename_playlist_input.clear();
                self.confirm_delete_playlist = None;
            }
        }
    }

    fn default_export_path(&self, name: &str) -> String {
        let base = if !self.ui_settings.music_dir.trim().is_empty() {
            PathBuf::from(&self.ui_settings.music_dir).join("Playlists")
        } else {
            PathBuf::from(&self.ui_settings.downloads_dir)
        };
        base.join(format!("{}.m3u8", sanitize_filename(name, "playlist")))
            .to_string_lossy()
            .into_owned()
    }

    fn refresh_suggested_playlists(&mut self) {
        self.suggested_req_id += 1;
        let req_id = self.suggested_req_id;
        let db_path = self.db_path.clone();
        let party = self.ui_settings.party_mode_mix;
        let tx = self.bg_tx.clone();
        thread::spawn(move || {
            let now_ts = current_unix_secs();
            let bucket = hour_bucket_from_unix(now_ts, -5);
            let items = LibraryDb::open(&db_path)
                .map(|db| {
                    let all = db.list_tracks(None).unwrap_or_default();
                    let rx = db.list_reactions("all").unwrap_or_default();
                    let ev = db.list_recent_events(5000).unwrap_or_default();
                    suggest_smart_mixes(&all, &rx, &ev, now_ts, bucket, party)
                })
                .unwrap_or_default();
            let _ = tx.send(BgEvent::SuggestedPlaylistsReady { req_id, items });
        });
    }

    fn reload_taste_state(&mut self) {
        let rx_list = self.db.list_reactions("all").unwrap_or_default();
        let ev_list = self.db.list_recent_events(5000).unwrap_or_default();
        self.taste_profile = build_taste_profile(&rx_list, &ev_list, current_unix_secs());
        self.reactions_map = rx_list
            .into_iter()
            .map(|r| (r.track_uid.clone(), r))
            .collect();
    }

    fn current_track_uid(&self) -> Option<String> {
        let meta = self.now_playing.as_ref()?;
        let src = if meta.is_live {
            "radio"
        } else if meta.is_remote {
            "streaming"
        } else {
            "local"
        };
        Some(make_track_uid(&meta.artist, &meta.title, src, &meta.title))
    }

    fn compute_explore_seeds(&self) -> (Vec<String>, Vec<String>, Vec<String>) {
        // Si no hay biblioteca local ni reacciones, no se activa personalización.
        if self.tracks.is_empty() && self.reactions_map.is_empty() {
            return (Vec::new(), Vec::new(), Vec::new());
        }
        let mut disliked_tracks = Vec::new();
        let mut artist_scores: HashMap<String, (f64, String)> = HashMap::new();

        for rx in self.reactions_map.values() {
            let ak = norm_catalog_key(&rx.artist);
            let tk = norm_catalog_key(&rx.title);
            if rx.vote < 0 && !self.ui_settings.party_mode_mix {
                disliked_tracks.push(format!("{ak}::{tk}"));
                artist_scores
                    .entry(ak.clone())
                    .and_modify(|(s, _)| *s -= 5.0)
                    .or_insert((-5.0, rx.artist.clone()));
            } else if rx.is_favorite {
                artist_scores
                    .entry(ak)
                    .and_modify(|(s, _)| *s += 8.0)
                    .or_insert((8.0, rx.artist.clone()));
            } else if rx.vote > 0 {
                artist_scores
                    .entry(ak)
                    .and_modify(|(s, _)| *s += 4.0)
                    .or_insert((4.0, rx.artist.clone()));
            }
        }
        // Incorporar frecuencias de biblioteca local (con peso adicional por reproducciones).
        for t in &self.tracks {
            let ak = norm_catalog_key(&t.artist);
            if ak.is_empty() || ak == "various artists" || ak == "artista desconocido" {
                continue;
            }
            let boost = 1.0 + (t.play_count as f64 * 0.6).min(6.0);
            artist_scores
                .entry(ak)
                .and_modify(|(s, _)| *s += boost)
                .or_insert((boost, t.artist.clone()));
        }

        let mut disliked_artists = Vec::new();
        let mut positives = Vec::new();
        for (k, (score, label)) in artist_scores {
            if score < -1.0 {
                disliked_artists.push(k);
            } else if score > 0.0 {
                positives.push((score, label));
            }
        }
        positives.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        let seeds: Vec<String> = positives.into_iter().take(4).map(|(_, l)| l).collect();
        (seeds, disliked_artists, disliked_tracks)
    }

    fn load_catalog_explore(&mut self) {
        self.catalog_req_id += 1;
        let req_id = self.catalog_req_id;
        let q = self.streaming_query.trim().to_string();
        let (seeds, dis_art, dis_tr) = if q.is_empty() {
            self.compute_explore_seeds()
        } else {
            (Vec::new(), Vec::new(), Vec::new())
        };
        self.catalog_loading = true;
        self.catalog_error = None;
        self.catalog_artist_detail = None;
        self.catalog_album_detail = None;
        self.catalog_playlist_detail = None;
        let tx = self.bg_tx.clone();
        thread::spawn(move || {
            let (res, used_seeds) = if q.is_empty() {
                match fetch_deezer_personalized(&seeds, &dis_art, &dis_tr, 15) {
                    Ok((cat, used)) => (Ok(cat), used),
                    Err(e) => (Err(e.to_string()), Vec::new()),
                }
            } else {
                (search_deezer_universal(&q, 15).map_err(|e| e.to_string()), Vec::new())
            };
            let _ = tx.send(BgEvent::CatalogLoaded {
                req_id,
                seeds: used_seeds,
                result: res,
            });
        });
    }

    fn load_extra_streaming(&mut self, mode: u8) {
        self.streaming_req_id += 1;
        let req_id = self.streaming_req_id;
        let q = self.streaming_query.trim().to_string();
        self.streaming_loading = true;
        self.streaming_error = None;
        self.streaming_loaded_once = true;
        self.selected_remote_album = None;
        let tx = self.bg_tx.clone();
        thread::spawn(move || {
            let res = if mode == 2 {
                search_soundcloud_tracks(&q, 24)
            } else {
                let query = if q.is_empty() { "indie rock" } else { q.as_str() };
                search_ytmusic(query, 24)
            }
            .map_err(|e| e.to_string());
            let _ = tx.send(BgEvent::StreamingLoaded { req_id, result: res });
        });
    }

    fn request_resolve_and_play(
        &mut self,
        artist: String,
        title: String,
        dur_ms: Option<u64>,
        artwork_url: Option<String>,
        album_hint: Option<String>,
    ) {
        // Primero revisa si ya existe en la biblioteca local para priorizar FLAC/local.
        let na = normalize_key_part(&artist);
        let nt = normalize_key_part(&title);
        if let Some(local) = self
            .tracks
            .iter()
            .find(|t| normalize_key_part(&t.artist) == na && normalize_key_part(&t.title) == nt)
            .cloned()
        {
            self.stream_resolving = false;
            self.play_collection(vec![local], 0);
            self.set_toast(format!("Reproduciendo copia local: {artist} — {title}"));
            return;
        }
        self.stream_resolve_seq += 1;
        let _seq = self.stream_resolve_seq;
        self.stream_resolving = true;
        self.playing_remote = true;
        self.set_toast(format!("{} ({artist} — {title})", t("stream.resolving")));
        let tx = self.bg_tx.clone();
        thread::spawn(move || {
            let (res, trace) = resolve_streaming_audio_with_trace(&artist, &title, dur_ms);
            let _ = tx.send(BgEvent::ResolvedAudioReady {
                title,
                artist,
                duration_hint_ms: dur_ms,
                artwork_hint_url: artwork_url,
                album_hint,
                trace,
                result: res.map_err(|e| e.to_string()),
            });
        });
    }

    fn play_stream_queue_entry(&mut self, idx: usize) {
        let Some(entry) = self.stream_queue.get(idx).cloned() else {
            return;
        };
        self.stream_queue_idx = idx;
        match entry {
            StreamQueueEntry::Direct(item) => self.play_streaming_track(item),
            StreamQueueEntry::Catalog(ct) => {
                self.request_resolve_and_play(
                    ct.artist,
                    ct.title,
                    (ct.duration_ms > 0).then_some(ct.duration_ms),
                    ct.cover_url,
                    (!ct.album.trim().is_empty()).then_some(ct.album),
                );
            }
        }
    }

    fn advance_stream_queue(&mut self, from_eos: bool) {
        if self.stream_queue.is_empty() {
            if !from_eos {
                let _ = self.engine.send(EngineCommand::Stop);
            }
            return;
        }
        let repeat = self.queue.repeat_mode();
        if from_eos && repeat == RepeatMode::One {
            self.play_stream_queue_entry(self.stream_queue_idx);
            return;
        }
        let next_idx = if self.queue.is_shuffle() && self.stream_queue.len() > 1 {
            let seed = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.subsec_nanos() as usize)
                .unwrap_or(1);
            let candidate = seed % self.stream_queue.len();
            if candidate == self.stream_queue_idx {
                (candidate + 1) % self.stream_queue.len()
            } else {
                candidate
            }
        } else if self.stream_queue_idx + 1 < self.stream_queue.len() {
            self.stream_queue_idx + 1
        } else if repeat == RepeatMode::All || !from_eos {
            0
        } else {
            self.set_toast("Fin del álbum / lista en streaming");
            return;
        };
        self.play_stream_queue_entry(next_idx);
    }

    fn prev_stream_queue(&mut self) {
        if self.snap.position_ms > 3_000 || self.stream_queue.is_empty() {
            let _ = self.engine.send(EngineCommand::SeekMs(0));
            self.snap.position_ms = 0;
            self.lyrics_manual_hold_ticks = 0;
            self.last_active_lyric_idx = None;
            return;
        }
        let prev_idx = if self.stream_queue_idx > 0 {
            self.stream_queue_idx - 1
        } else {
            self.stream_queue.len() - 1
        };
        self.play_stream_queue_entry(prev_idx);
    }

    fn build_debug_report(&self) -> String {
        let ffmpeg = ainsuca_online::find_binary("ffmpeg")
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "NO ENCONTRADO".into());
        let audio_backend = if cfg!(windows) {
            "WinMM waveOut (nativo Windows 7–11)".to_string()
        } else {
            ainsuca_online::find_binary("pw-cat")
                .map(|p| format!("pw-cat ({})", p.display()))
                .unwrap_or_else(|| "NO ENCONTRADO".into())
        };
        let tail = logger::read_log_tail(40);
        format!(
            "Ainsuca v{}\nSO: {} ({})\nffmpeg: {}\nAudio: {}\nEstado audio: {:?} | buffering: {} | buffer_ms: {}\nRemoto: {} | en vivo: {} | stream_queue: {}/{}\nÚltimo error: {}\nLog: {}\n\n--- Últimos eventos ---\n{}\n",
            ainsuca_online::CURRENT_VERSION,
            std::env::consts::OS,
            std::env::consts::ARCH,
            ffmpeg,
            audio_backend,
            self.snap.state,
            self.snap.buffering,
            self.snap.buffer_ms,
            self.playing_remote,
            self.snap.is_live,
            self.stream_queue_idx + usize::from(!self.stream_queue.is_empty()),
            self.stream_queue.len(),
            self.snap.last_error.as_deref().unwrap_or("ninguno"),
            logger::log_file_path().display(),
            tail
        )
    }

    fn start_duplicates_scan(&mut self) {
        self.duplicates_req_id += 1;
        let req_id = self.duplicates_req_id;
        let db_path = self.db_path.clone();
        let tx = self.bg_tx.clone();
        thread::spawn(move || {
            if let Ok(db) = LibraryDb::open(&db_path)
                && let Ok(all) = db.list_tracks(None)
            {
                let report = find_duplicates(all);
                let _ = tx.send(BgEvent::DuplicatesReady { req_id, report });
            }
        });
    }

    fn start_discovery(&mut self) {
        if self.discovery_loading {
            return;
        }
        let mut seeds = Vec::new();
        if let Some(np) = &self.now_playing
            && !np.is_live
            && !np.artist.trim().is_empty()
        {
            seeds.push(np.artist.clone());
        }
        if let Ok(top) = self.db.list_artists(5) {
            for (name, _) in top {
                if !seeds.iter().any(|s| s.eq_ignore_ascii_case(&name)) {
                    seeds.push(name);
                }
                if seeds.len() >= 3 {
                    break;
                }
            }
        }
        if seeds.is_empty() {
            self.set_toast("Escanea música o reproduce un artista para sugerencias");
            return;
        }
        self.discovery_req_id += 1;
        let req_id = self.discovery_req_id;
        self.discovery_loading = true;
        let tx = self.bg_tx.clone();
        thread::spawn(move || {
            let data = fetch_discovery_suggestions(&seeds);
            let _ = tx.send(BgEvent::DiscoveryLoaded { req_id, data });
        });
    }

    pub(crate) fn primary_music_dir(&self) -> Option<PathBuf> {
        let legacy = self.ui_settings.music_dir.trim();
        if !legacy.is_empty() {
            return Some(PathBuf::from(legacy));
        }
        self.ui_settings
            .music_dirs
            .iter()
            .map(|s| s.trim())
            .find(|s| !s.is_empty())
            .map(PathBuf::from)
    }

    pub(crate) fn active_download_count(&self) -> usize {
        self.downloads.iter().filter(|d| d.is_pending_or_active()).count()
    }

    fn spawn_download_worker(&mut self, idx: usize) {
        let entry = &mut self.downloads[idx];
        let Some(url) = entry.item.stream_url.clone() else {
            entry.status = DownloadStatus::Failed("enlace de descarga no disponible".into());
            return;
        };
        entry.cancel_flag = Arc::new(AtomicBool::new(false));
        entry.progress = DownloadProgress::new();
        entry.bytes_done = 0;
        entry.bytes_total = None;
        entry.status = DownloadStatus::Downloading;
        entry.indexed = false;
        entry.index_error = None;

        let id = entry.id;
        let dest_dir = entry.dest_dir.clone();
        let file_stem = entry.file_stem.clone();
        let referer = entry.item.referer.clone();
        let user_agent = entry.item.user_agent.clone();
        let organize_in_library = entry.organize_in_library;
        let cancel_flag = Arc::clone(&entry.cancel_flag);
        let prog_done = Arc::clone(&entry.progress.done);
        let prog_total = Arc::clone(&entry.progress.total);
        let db_path = self.db_path.clone();
        let music_dir = self.primary_music_dir();
        let tx = self.bg_tx.clone();

        thread::spawn(move || {
            let res = download_file_with_progress(
                &url,
                &dest_dir,
                &file_stem,
                referer.as_deref(),
                user_agent.as_deref(),
                180 * 1024 * 1024,
                &cancel_flag,
                |done, total| {
                    prog_done.store(done, Ordering::Relaxed);
                    if let Some(t) = total {
                        prog_total.store(t, Ordering::Relaxed);
                    }
                },
            );
            match res {
                Ok((actual_dest, bytes)) => {
                    prog_done.store(bytes, Ordering::Relaxed);
                    let mut indexed = false;
                    let mut index_error = None;
                    if organize_in_library {
                        match music_dir {
                            Some(ref mdir) if mdir.is_dir() => {
                                if let Some(parent) = actual_dest.parent() {
                                    match LibraryDb::open(&db_path)
                                        .and_then(|mut db| scan_directory(&mut db, parent, false))
                                    {
                                        Ok(_) => indexed = true,
                                        Err(e) => index_error = Some(e.to_string()),
                                    }
                                }
                            }
                            _ => {
                                index_error = Some(
                                    "carpeta de biblioteca no disponible para indexar".into(),
                                );
                            }
                        }
                    }
                    let _ = tx.send(BgEvent::DownloadFinished {
                        id,
                        dest: actual_dest.to_string_lossy().into_owned(),
                        bytes,
                        indexed,
                        index_error,
                        cancelled: false,
                        error: None,
                    });
                }
                Err(e) => {
                    let cancelled = cancel_flag.load(Ordering::Relaxed);
                    let _ = tx.send(BgEvent::DownloadFinished {
                        id,
                        dest: dest_dir.join(&file_stem).to_string_lossy().into_owned(),
                        bytes: 0,
                        indexed: false,
                        index_error: None,
                        cancelled,
                        error: if cancelled { None } else { Some(e.to_string()) },
                    });
                }
            }
        });
    }

    fn pump_download_queue(&mut self) {
        loop {
            let running = self.downloads.iter().filter(|d| d.is_active()).count();
            if running >= MAX_CONCURRENT_DOWNLOADS {
                break;
            }
            let Some(next_idx) = self
                .downloads
                .iter()
                .position(|d| matches!(d.status, DownloadStatus::Queued))
            else {
                break;
            };
            self.spawn_download_worker(next_idx);
        }
    }

    fn enqueue_download_silent(&mut self, item: StreamingItem, organize_in_library: bool) -> bool {
        let Some(url) = item.stream_url.clone() else {
            return false;
        };
        if !is_http_url(&url) {
            return false;
        }
        let dl_key = format!("{}::{}", item.source, item.id);
        if self
            .downloads
            .iter()
            .any(|d| d.key == dl_key && d.is_pending_or_active())
        {
            return false;
        }
        let music_dir = self.primary_music_dir();
        if organize_in_library && music_dir.is_none() {
            return false;
        }
        if !organize_in_library && self.ui_settings.downloads_dir.trim().is_empty() {
            return false;
        }
        let artist_s = sanitize_filename(&item.artist, "Artista");
        let title_s = sanitize_filename(&item.title, "Cancion");
        let album_s = sanitize_filename(&album_folder_for_item(&item), "Singles");
        let (dest_dir, file_stem) = if organize_in_library {
            (music_dir.unwrap().join(&artist_s).join(&album_s), title_s)
        } else {
            (
                PathBuf::from(self.ui_settings.downloads_dir.trim()),
                format!("{artist_s} - {title_s}"),
            )
        };
        self.download_seq += 1;
        let id = self.download_seq;
        self.downloads.push(DownloadEntry {
            id,
            key: dl_key,
            item,
            organize_in_library,
            dest_dir,
            file_stem,
            dest_path: None,
            bytes_done: 0,
            bytes_total: None,
            status: DownloadStatus::Queued,
            indexed: false,
            importing: false,
            index_error: None,
            cancel_flag: Arc::new(AtomicBool::new(false)),
            progress: DownloadProgress::new(),
        });
        true
    }

    fn start_download_batch(&mut self, items: Vec<StreamingItem>, organize_in_library: bool) {
        if organize_in_library && self.primary_music_dir().is_none() {
            self.set_toast("Configura tu carpeta de música en Ajustes");
            return;
        }
        if !organize_in_library && self.ui_settings.downloads_dir.trim().is_empty() {
            self.set_toast("Configura tu carpeta de descargas en Ajustes");
            return;
        }
        let mut tracks_added = 0usize;
        let mut albums_to_expand = Vec::new();
        for it in items {
            if it.kind == StreamingKind::Album {
                albums_to_expand.push(it);
            } else if self.enqueue_download_silent(it, organize_in_library) {
                tracks_added += 1;
            }
        }
        self.pump_download_queue();
        if albums_to_expand.is_empty() {
            if tracks_added == 1 {
                self.set_toast("Añadida a la cola de descargas");
            } else {
                self.set_toast(format!("Añadidas {tracks_added} canciones a la cola de descargas"));
            }
            return;
        }
        let alb_n = albums_to_expand.len();
        self.set_toast(format!("Resolviendo {alb_n} álbumes para descargar en lote…"));
        let tx = self.bg_tx.clone();
        thread::spawn(move || {
            let mut resolved_tracks = Vec::new();
            let mut ok_n = 0usize;
            let mut fail_n = 0usize;
            for alb in albums_to_expand {
                let res = if alb.source == "MusicMP3" {
                    fetch_musicmp3_album_tracks(
                        &alb.id,
                        &alb.artist,
                        &alb.title,
                        alb.artwork_url.as_deref(),
                    )
                } else {
                    fetch_archive_tracks(&alb.id)
                };
                match res {
                    Ok(mut tlist) => {
                        ok_n += 1;
                        resolved_tracks.append(&mut tlist);
                    }
                    Err(_) => fail_n += 1,
                }
            }
            let _ = tx.send(BgEvent::BatchAlbumTracksResolved {
                tracks: resolved_tracks,
                albums_resolved: ok_n,
                albums_failed: fail_n,
                organize_in_library,
            });
        });
    }

    fn start_catalog_download(
        &mut self,
        pending: PendingCatalogDownload,
        organize_in_library: bool,
    ) {
        if organize_in_library && self.primary_music_dir().is_none() {
            self.set_toast("Configura tu carpeta de música en Ajustes");
            return;
        }
        if !organize_in_library && self.ui_settings.downloads_dir.trim().is_empty() {
            self.set_toast("Configura tu carpeta de descargas en Ajustes");
            return;
        }
        self.set_toast("Resolviendo fuentes de audio para descargar…");
        let tx = self.bg_tx.clone();
        thread::spawn(move || {
            let targets: Vec<CatalogTrack> = match pending {
                PendingCatalogDownload::Track(t) => vec![t],
                PendingCatalogDownload::Album(al) => fetch_deezer_album_tracks(al.id)
                    .map(|(_, trs)| trs)
                    .unwrap_or_default(),
                PendingCatalogDownload::Tracks { tracks, .. } => tracks,
            };
            let mut resolved = Vec::new();
            let mut failed = 0usize;
            for t in targets {
                let dur = (t.duration_ms > 0).then_some(t.duration_ms);
                match resolve_streaming_audio(&t.artist, &t.title, dur) {
                    Ok(mut item) => {
                        if item.artwork_url.is_none() {
                            item.artwork_url = t.cover_url.clone();
                        }
                        if !t.album.trim().is_empty()
                            && (item.meta.trim().is_empty() || item.meta.eq_ignore_ascii_case("MP3"))
                        {
                            item.meta = t.album.clone();
                        }
                        resolved.push(item);
                    }
                    Err(_) => failed += 1,
                }
            }
            let _ = tx.send(BgEvent::CatalogTracksResolved {
                tracks: resolved,
                failed,
                organize_in_library,
            });
        });
    }

    fn reload_library_views(&mut self, reset_visible: bool) {
        let prev_albums_vis = self.albums_visible;
        let prev_tracks_vis = self.tracks_visible;
        if let Ok(s) = self.db.stats() {
            self.stats = s;
        }
        let q = self.search_query.trim();
        let q_opt = if q.is_empty() { None } else { Some(q) };

        if let Ok(mut a) = self.db.list_albums(q_opt) {
            a.retain(|alb| match self.album_filter {
                AlbumFilter::All => true,
                AlbumFilter::Flac => alb.format.eq_ignore_ascii_case("flac"),
                AlbumFilter::Mp3 => alb.format.eq_ignore_ascii_case("mp3"),
                AlbumFilter::WithCover => alb.has_embedded_cover || alb.cover_path.is_some(),
            });
            match self.album_sort {
                AlbumSort::AlbumAsc => {
                    a.sort_by(|x, y| x.album.to_lowercase().cmp(&y.album.to_lowercase()));
                }
                AlbumSort::ArtistAsc => {
                    a.sort_by(|x, y| {
                        x.artist
                            .to_lowercase()
                            .cmp(&y.artist.to_lowercase())
                            .then_with(|| x.album.to_lowercase().cmp(&y.album.to_lowercase()))
                    });
                }
                AlbumSort::YearDesc => {
                    a.sort_by(|x, y| y.year.unwrap_or(0).cmp(&x.year.unwrap_or(0)));
                }
                AlbumSort::YearAsc => {
                    a.sort_by(|x, y| x.year.unwrap_or(9999).cmp(&y.year.unwrap_or(9999)));
                }
                AlbumSort::TracksDesc => {
                    a.sort_by(|x, y| y.track_count.cmp(&x.track_count));
                }
                AlbumSort::DurationDesc => {
                    a.sort_by(|x, y| y.duration_ms.cmp(&x.duration_ms));
                }
            }
            self.albums = a;
            self.albums_visible = if reset_visible {
                INITIAL_ALBUMS_SHOWN.min(self.albums.len())
            } else {
                prev_albums_vis
                    .max(INITIAL_ALBUMS_SHOWN)
                    .min(self.albums.len())
            };
        }
        let mut tracks = if q.is_empty() {
            self.db.list_tracks(None).unwrap_or_default()
        } else {
            self.db.search(q, 2_000).unwrap_or_default()
        };
        tracks.retain(|t| match self.track_filter {
            TrackFilter::All => true,
            TrackFilter::Flac => t.format.eq_ignore_ascii_case("flac"),
            TrackFilter::Mp3 => t.format.eq_ignore_ascii_case("mp3"),
            TrackFilter::WithRg => t.rg_track_gain_db.is_some(),
            TrackFilter::WithMood => t.mood_path.is_some(),
        });
        match self.track_sort {
            TrackSort::ArtistAsc => {
                tracks.sort_by(|x, y| {
                    x.artist
                        .to_lowercase()
                        .cmp(&y.artist.to_lowercase())
                        .then_with(|| x.album.to_lowercase().cmp(&y.album.to_lowercase()))
                        .then_with(|| x.track_number.cmp(&y.track_number))
                });
            }
            TrackSort::TitleAsc => {
                tracks.sort_by(|x, y| x.title.to_lowercase().cmp(&y.title.to_lowercase()));
            }
            TrackSort::AlbumAsc => {
                tracks.sort_by(|x, y| {
                    x.album
                        .to_lowercase()
                        .cmp(&y.album.to_lowercase())
                        .then_with(|| x.track_number.cmp(&y.track_number))
                });
            }
            TrackSort::DurationDesc => {
                tracks.sort_by(|x, y| y.duration_ms.cmp(&x.duration_ms));
            }
            TrackSort::PlaysDesc => {
                tracks.sort_by(|x, y| {
                    y.play_count
                        .cmp(&x.play_count)
                        .then_with(|| x.title.to_lowercase().cmp(&y.title.to_lowercase()))
                });
            }
            TrackSort::YearDesc => {
                tracks.sort_by(|x, y| y.year.unwrap_or(0).cmp(&x.year.unwrap_or(0)));
            }
        }
        self.tracks = tracks;
        self.tracks_visible = if reset_visible {
            INITIAL_TRACKS_SHOWN.min(self.tracks.len())
        } else {
            prev_tracks_vis
                .max(INITIAL_TRACKS_SHOWN)
                .min(self.tracks.len())
        };
        self.featured_tracks = self.db.list_top_tracks(8).unwrap_or_default();

        if let Ok(mut artists) = self.db.list_artist_summaries(q_opt) {
            match self.artist_sort {
                ArtistSort::NameAsc => {
                    artists.sort_by(|x, y| x.artist.to_lowercase().cmp(&y.artist.to_lowercase()));
                }
                ArtistSort::TracksDesc => {
                    artists.sort_by(|x, y| y.track_count.cmp(&x.track_count));
                }
                ArtistSort::AlbumsDesc => {
                    artists.sort_by(|x, y| y.album_count.cmp(&x.album_count));
                }
                ArtistSort::DurationDesc => {
                    artists.sort_by(|x, y| y.duration_ms.cmp(&x.duration_ms));
                }
            }
            self.artists = artists;
            if let Some(ref cur) = self.selected_artist.clone() {
                if self.artists.iter().any(|a| &a.artist == cur) {
                    self.artist_tracks = self.db.list_tracks_by_artist(cur).unwrap_or_default();
                } else {
                    self.selected_artist = None;
                    self.artist_tracks.clear();
                }
            }
            if self.selected_artist.is_none()
                && let Some(first) = self.artists.first()
            {
                let name = first.artist.clone();
                self.artist_tracks = self.db.list_tracks_by_artist(&name).unwrap_or_default();
                self.selected_artist = Some(name);
            }
        }

        if let Some((ref cur_alb, _)) = self.selected_album.clone() {
            if let Some(updated) = self
                .albums
                .iter()
                .find(|a| a.album == cur_alb.album && a.artist == cur_alb.artist)
                .cloned()
            {
                let alb_tracks = self
                    .db
                    .list_tracks_by_album(&updated.album, &updated.artist)
                    .unwrap_or_default();
                self.selected_album = Some((updated, alb_tracks));
            } else {
                self.selected_album = None;
            }
        }
        self.request_visible_album_covers();
    }

    fn album_cover_key(a: &AlbumSummary) -> String {
        format!("alb:{}::{}", a.artist, a.album)
    }

    fn request_visible_album_covers(&mut self) {
        let end = self.albums_visible.min(self.albums.len());
        for a in &self.albums[..end] {
            if a.has_embedded_cover || a.cover_path.is_some() {
                self.covers.request_local(
                    Self::album_cover_key(a),
                    PathBuf::from(&a.representative_path),
                    a.cover_path.clone(),
                );
            }
        }
    }

    fn request_home_covers(&mut self) {
        let picks = self.home_showcase_albums();
        for a in &picks {
            if a.has_embedded_cover || a.cover_path.is_some() {
                self.covers.request_local(
                    Self::album_cover_key(a),
                    PathBuf::from(&a.representative_path),
                    a.cover_path.clone(),
                );
            }
        }
        for t in &self.featured_tracks {
            let key = format!("alb:{}::{}", t.artist, t.album);
            self.covers
                .request_local(key, PathBuf::from(&t.path), t.cover_path.clone());
        }
    }

    fn home_showcase_albums(&self) -> Vec<AlbumSummary> {
        let mut candidates: Vec<&AlbumSummary> = self
            .albums
            .iter()
            .filter(|a| a.has_embedded_cover || a.cover_path.is_some())
            .collect();
        candidates.sort_by(|a, b| {
            let a_flac = (a.format == "flac") as u8;
            let b_flac = (b.format == "flac") as u8;
            b_flac
                .cmp(&a_flac)
                .then_with(|| b.track_count.cmp(&a.track_count))
                .then_with(|| a.album.cmp(&b.album))
        });
        candidates.into_iter().take(12).cloned().collect()
    }

    fn request_track_cover(&mut self, t: &Track) {
        let key = format!("alb:{}::{}", t.artist, t.album);
        self.covers
            .request_local(key, PathBuf::from(&t.path), t.cover_path.clone());
    }

    fn sync_upcoming(&self) {
        if self.playing_remote {
            return;
        }
        let next = self.queue.peek_next().map(track_to_play_item);
        let _ = self.engine.send(EngineCommand::SetUpcoming(next));
    }

    fn load_current_mood(&mut self) {
        self.current_mood = self
            .queue
            .current()
            .and_then(|t| t.mood_path.as_deref())
            .and_then(|p| Moodbar::from_path(Path::new(p)).ok());
    }

    fn ensure_lyrics_loaded(&mut self, force: bool) {
        let Some(np) = self.now_playing.clone() else {
            return;
        };
        if np.is_live {
            self.lyrics_data = None;
            self.lyrics_loading = false;
            self.lyrics_error = None;
            self.lyrics_is_saved = false;
            self.lyrics_source_label.clear();
            return;
        }
        let sig = lyrics_track_key(&np.artist, &np.title);
        if !force
            && sig == self.lyrics_track_sig
            && (self.lyrics_loading || self.lyrics_data.is_some())
        {
            return;
        }
        self.lyrics_track_sig = sig.clone();
        self.last_active_lyric_idx = None;
        self.lyrics_error = None;

        // Prioridad 1: letra guardada/corregida localmente en SQLite (funciona offline).
        if !force
            && let Ok(Some((raw, offset_ms, source))) = self.db.load_lyrics(&sig)
        {
            let parsed = lyrics_from_raw_text(&raw, &np.title, &np.artist);
            self.lyrics_data = Some(parsed);
            self.lyrics_offset_ms = offset_ms;
            self.lyrics_is_saved = true;
            self.lyrics_loading = false;
            self.lyrics_source_label = if source == "lrclib-manual" {
                "LRCLIB (elegida)".into()
            } else {
                "Guardada".into()
            };
            return;
        }

        self.lyrics_req_id += 1;
        let req_id = self.lyrics_req_id;
        self.lyrics_loading = true;
        self.lyrics_data = None;
        self.lyrics_offset_ms = 0;
        self.lyrics_is_saved = false;
        self.lyrics_source_label.clear();
        let dur_secs = self
            .current_streaming_item
            .as_ref()
            .and_then(|s| s.duration_ms)
            .or_else(|| {
                if !self.playing_remote {
                    self.queue.current().map(|t| t.duration_ms)
                } else {
                    self.snap.duration_ms
                }
            })
            .filter(|&ms| ms > 0)
            .map(|ms| ms / 1000);
        let title = np.title;
        let artist = np.artist;
        let tx = self.bg_tx.clone();
        thread::spawn(move || {
            let res = fetch_lrclib_lyrics_with_duration(&title, &artist, dur_secs)
                .map_err(|e| e.to_string());
            let _ = tx.send(BgEvent::LyricsLoaded {
                req_id,
                result: res,
            });
        });
    }

    fn ensure_rich_info_loaded(&mut self, force: bool) {
        let Some(np) = self.now_playing.clone() else {
            return;
        };
        if np.is_live {
            self.rich_info_req_id += 1;
            self.rich_info = None;
            self.rich_info_loading = false;
            self.rich_info_sig.clear();
            return;
        }
        if !force && !self.show_info_drawer && !self.ui_settings.backdrop_enabled {
            return;
        }
        let sig = format!(
            "{}::{}",
            normalize_key_part(&np.artist),
            normalize_key_part(&np.album)
        );
        if !force
            && sig == self.rich_info_sig
            && (self.rich_info_loading || self.rich_info.is_some())
        {
            return;
        }
        self.rich_info_req_id += 1;
        let req_id = self.rich_info_req_id;
        self.rich_info_sig = sig;
        self.rich_info_loading = true;
        let artist = np.artist;
        let album = np.album;
        let tx = self.bg_tx.clone();
        thread::spawn(move || {
            let info = fetch_rich_media_info(&artist, &album);
            let _ = tx.send(BgEvent::RichInfoLoaded { req_id, info });
        });
    }

    fn lyrics_panel_width(&self) -> f32 {
        let is_mobile = self.window_size.width < 700.0;
        let available = if is_mobile {
            self.window_size.width - 16.0 - 24.0 - 28.0
        } else {
            let drawer = if self.show_info_drawer { 316.0 + 18.0 } else { 0.0 };
            self.window_size.width - 36.0 - 86.0 - 16.0 - 44.0 - 24.0 - drawer
        };
        available.clamp(220.0, 760.0)
    }

    fn maybe_autoscroll_lyrics(&mut self) -> Task<Message> {
        if self.page != Page::NowPlaying
            || self.stage_mode != StageMode::Lyrics
            || self.lyrics_editing
            || self.lyrics_search_open
            || self.lyrics_manual_hold_ticks > 0
        {
            return Task::none();
        }
        let Some(data) = &self.lyrics_data else {
            return Task::none();
        };
        if !data.synced || data.cues.is_empty() {
            return Task::none();
        }
        let eff_pos = (self.snap.position_ms as i64 - self.lyrics_offset_ms).max(0) as u64;
        let active_idx = data
            .cues
            .iter()
            .rposition(|c| c.time_ms <= eff_pos)
            .unwrap_or(0);
        if self.last_active_lyric_idx != Some(active_idx) {
            self.last_active_lyric_idx = Some(active_idx);
            let is_mobile = self.window_size.width < 700.0;
            let stage_h = if self.lyrics_viewport_h > 80.0 {
                self.lyrics_viewport_h
            } else if is_mobile {
                280.0
            } else {
                420.0
            };
            let panel_w = self.lyrics_panel_width();
            let y = lyrics_layout::compute_lyric_scroll_y(
                &data.cues,
                active_idx,
                panel_w,
                stage_h,
                is_mobile,
                self.ui_settings.font_scale,
            );
            self.last_auto_scroll_y = y;
            self.ignore_scroll_ticks = 4;
            return operation::scroll_to(
                self.lyrics_scroll_id.clone(),
                scrollable::AbsoluteOffset {
                    x: Some(0.0),
                    y: Some(y),
                },
            );
        }
        Task::none()
    }

    fn persist_current_lyrics(&mut self, raw_text: &str, source: &str) {
        let Some(np) = &self.now_playing else {
            return;
        };
        let key = lyrics_track_key(&np.artist, &np.title);
        if let Err(e) = self
            .db
            .save_lyrics(&key, raw_text, self.lyrics_offset_ms, source)
        {
            self.toast = format!("Error guardando letra: {e}");
        } else {
            self.lyrics_is_saved = true;
        }
    }

    fn current_lyrics_raw_text(&self) -> String {
        let Some(data) = &self.lyrics_data else {
            return String::new();
        };
        if !data.raw_lrc.trim().is_empty() {
            data.raw_lrc.clone()
        } else if !data.cues.is_empty() {
            format_lrc(&data.cues)
        } else {
            data.plain_lines.join("\n")
        }
    }

    fn start_lyrics_search(&mut self) {
        let q = self.lyrics_search_query.trim().to_string();
        if q.is_empty() {
            return;
        }
        self.lyrics_candidates_req_id += 1;
        let req_id = self.lyrics_candidates_req_id;
        self.lyrics_candidates_loading = true;
        self.lyrics_candidates_error = None;
        let tx = self.bg_tx.clone();
        thread::spawn(move || {
            let res = fetch_lrclib_candidates(&q).map_err(|e| e.to_string());
            let _ = tx.send(BgEvent::LyricsCandidatesLoaded {
                req_id,
                result: res,
            });
        });
    }

    fn request_backdrop_for_track(&mut self, t: &Track) {
        let key = format!("bg:alb:{}::{}", t.artist, t.album);
        self.covers
            .request_local_backdrop(key.clone(), PathBuf::from(&t.path), t.cover_path.clone());
        self.fallback_backdrop_key = Some(key);
        self.preferred_backdrop_key = None;
    }

    fn set_now_playing(&mut self, meta: NowPlayingMeta) {
        let sig = lyrics_track_key(&meta.artist, &meta.title);
        if sig != self.lyrics_track_sig {
            self.lyrics_req_id += 1;
            self.lyrics_candidates_req_id += 1;
            self.lyrics_loading = false;
            self.lyrics_candidates_loading = false;
            self.lyrics_data = None;
            self.lyrics_error = None;
            self.lyrics_track_sig.clear();
            self.last_active_lyric_idx = None;
            self.lyrics_offset_ms = 0;
            self.lyrics_is_saved = false;
            self.lyrics_source_label.clear();
            self.lyrics_editing = false;
            self.lyrics_search_open = false;
            self.lyrics_search_query.clear();
            self.lyrics_candidates.clear();
            self.lyrics_candidates_error = None;
            self.lyrics_manual_hold_ticks = 0;
            self.ignore_scroll_ticks = 0;
            self.confirm_reset_lyrics = false;
            self.last_auto_scroll_y = 0.0;
        }
        if !meta.is_remote {
            self.current_streaming_item = None;
        }
        let info_sig = format!(
            "{}::{}",
            normalize_key_part(&meta.artist),
            normalize_key_part(&meta.album)
        );
        if info_sig != self.rich_info_sig {
            self.rich_info = None;
            self.rich_info_sig.clear();
        }
        self.now_playing = Some(meta);
        self.mpris_track_seq = self.mpris_track_seq.wrapping_add(1);
        self.sync_mpris();
        self.ensure_rich_info_loaded(false);
        if self.page == Page::NowPlaying && self.stage_mode == StageMode::Lyrics {
            self.ensure_lyrics_loaded(false);
        }
    }

    fn play_current_from_queue(&mut self) {
        if let Some(track) = self.queue.current().cloned() {
            self.playing_remote = false;
            self.pending_restore_seek_ms = None;
            let item = track_to_play_item(&track);
            let _ = self.engine.send(EngineCommand::PlayNow(item));
            self.schedule_settings_save();
            self.sync_upcoming();
            self.load_current_mood();
            self.request_track_cover(&track);
            self.request_backdrop_for_track(&track);
            let _ = self.db.increment_play_count(track.id);
            let rg_label = match (self.rg_enabled, track.rg_track_gain_db) {
                (true, Some(g)) => format!("{} · RG {g:+.1} dB", track.format.to_uppercase()),
                _ => track.format.to_uppercase(),
            };
            self.set_now_playing(NowPlayingMeta {
                title: track.title.clone(),
                artist: track.artist.clone(),
                album: track.album.clone(),
                subtitle: format!("{} · {}", track.artist, track.album),
                badge: rg_label,
                cover_key: Some(format!("alb:{}::{}", track.artist, track.album)),
                cover_fallback: track.album.clone(),
                art_url: None,
                is_live: false,
                is_remote: false,
            });
            self.set_toast(format!("{} — {}", track.artist, track.title));
        }
    }

    fn play_collection(&mut self, items: Vec<Track>, start_idx: usize) {
        if items.is_empty() {
            return;
        }
        let shuffle = self.queue.is_shuffle();
        let repeat = self.queue.repeat_mode();
        self.queue.clear();
        self.queue.set_repeat_mode(repeat);
        self.queue.extend(items);
        let _ = self.queue.jump_to(start_idx.min(self.queue.len() - 1));
        if shuffle {
            self.queue.reshuffle();
        }
        self.play_current_from_queue();
    }

    fn load_radio(&mut self) {
        self.radio_req_id += 1;
        let req_id = self.radio_req_id;
        let cat = self.radio_category;
        let query = if self.radio_query.trim().is_empty() {
            None
        } else {
            Some(self.radio_query.trim().to_string())
        };
        self.radio_loading = true;
        self.radio_error = None;
        self.radio_loaded_once = true;
        let tx = self.bg_tx.clone();
        thread::spawn(move || {
            let res = fetch_radio_browser(cat, query.as_deref(), 48).map_err(|e| e.to_string());
            let _ = tx.send(BgEvent::RadioLoaded {
                req_id,
                result: res,
            });
        });
    }

    fn load_streaming(&mut self) {
        self.streaming_req_id += 1;
        let req_id = self.streaming_req_id;
        let src = self.streaming_source;
        let m3_cat = self.musicmp3_cat;
        let genre = self.audius_genre;
        let arch_cat = self.archive_cat;
        let query = if self.streaming_query.trim().is_empty() {
            None
        } else {
            Some(self.streaming_query.trim().to_string())
        };
        self.streaming_loading = true;
        self.streaming_error = None;
        self.streaming_loaded_once = true;
        self.selected_remote_album = None;
        let tx = self.bg_tx.clone();
        thread::spawn(move || {
            let res = match src {
                StreamingSource::MusicMp3 => {
                    fetch_musicmp3_catalog_full(m3_cat, query.as_deref(), 120)
                }
                StreamingSource::Audius => fetch_audius_tracks(genre, query.as_deref(), 40),
                StreamingSource::HearThis => fetch_hearthis_tracks(query.as_deref(), 36),
                StreamingSource::Archive => fetch_archive_albums(arch_cat, query.as_deref(), 36),
            }
            .map_err(|e| e.to_string());
            let _ = tx.send(BgEvent::StreamingLoaded {
                req_id,
                result: res,
            });
        });
    }

    fn load_remote_album(&mut self, album: StreamingItem) {
        self.remote_album_req_id += 1;
        let req_id = self.remote_album_req_id;
        self.remote_album_loading = true;
        let album_clone = album.clone();
        let tx = self.bg_tx.clone();
        thread::spawn(move || {
            let res = if album_clone.source == "MusicMP3" {
                fetch_musicmp3_album_tracks(
                    &album_clone.id,
                    &album_clone.artist,
                    &album_clone.title,
                    album_clone.artwork_url.as_deref(),
                )
            } else {
                fetch_archive_tracks(&album_clone.id)
            }
            .map_err(|e| e.to_string());
            let _ = tx.send(BgEvent::RemoteAlbumLoaded {
                req_id,
                album: album_clone,
                result: res,
            });
        });
    }

    fn play_radio_station(&mut self, st: RadioStation) {
        self.playing_remote = true;
        let item = PlayItem::from_stream(st.stream_url.clone(), None, None, true, None);
        let _ = self.engine.send(EngineCommand::SetUpcoming(None));
        let _ = self.engine.send(EngineCommand::PlayNow(item));
        self.current_mood = None;
        self.current_streaming_item = None;
        let cover_key = format!("rad:{}", st.id);
        if let Some(ref url) = st.artwork_url {
            self.covers.request_url(cover_key.clone(), url.clone());
            let bg_key = format!("bg:rad:{}", st.id);
            self.covers.request_url_backdrop(bg_key.clone(), url.clone());
            self.fallback_backdrop_key = Some(bg_key);
        } else {
            self.fallback_backdrop_key = None;
        }
        self.preferred_backdrop_key = None;
        let codec_info = if st.bitrate_kbps > 0 {
            format!("{} {}k", st.codec, st.bitrate_kbps)
        } else {
            st.codec.clone()
        };
        self.set_now_playing(NowPlayingMeta {
            title: st.name.clone(),
            artist: st.source.clone(),
            album: String::new(),
            subtitle: format!("{} · {}", st.source, st.country),
            badge: format!("EN VIVO · {codec_info}"),
            cover_key: st.artwork_url.as_ref().map(|_| cover_key),
            cover_fallback: st.name.clone(),
            art_url: st.artwork_url.clone(),
            is_live: true,
            is_remote: true,
        });
        self.toast = format!("Radio en vivo: {}", st.name);
    }

    fn play_streaming_track(&mut self, item: StreamingItem) {
        let Some(raw_url) = item.stream_url.clone() else {
            return;
        };
        if raw_url.starts_with("sc-transcode:") || raw_url.starts_with("ytdlp:") {
            let mut item_clone = item.clone();
            let title = item.title.clone();
            let artist = item.artist.clone();
            let tx = self.bg_tx.clone();
            self.set_toast(format!("Resolviendo audio de {}…", item.source));
            thread::spawn(move || {
                let res = if raw_url.starts_with("sc-transcode:") {
                    resolve_soundcloud_stream(&raw_url)
                } else {
                    resolve_ytdlp_stream(&raw_url)
                };
                match res {
                    Ok(direct) => {
                        item_clone.stream_url = Some(direct);
                        let _ = tx.send(BgEvent::ResolvedAudioReady {
                            title,
                            artist,
                            duration_hint_ms: item_clone.duration_ms,
                            artwork_hint_url: item_clone.artwork_url.clone(),
                            album_hint: (!item_clone.meta.trim().is_empty()).then(|| item_clone.meta.clone()),
                            trace: vec!["Resolución directa completada".into()],
                            result: Ok(item_clone),
                        });
                    }
                    Err(e) => {
                        let _ = tx.send(BgEvent::ResolvedAudioReady {
                            title,
                            artist,
                            duration_hint_ms: None,
                            artwork_hint_url: None,
                            album_hint: None,
                            trace: vec![format!("Resolución directa falló: {e}")],
                            result: Err(e.to_string()),
                        });
                    }
                }
            });
            return;
        }
        let url = raw_url;
        self.playing_remote = true;
        let play = PlayItem::from_stream(
            url,
            item.referer.clone(),
            item.user_agent.clone(),
            false,
            item.duration_ms,
        );
        let _ = self.engine.send(EngineCommand::SetUpcoming(None));
        let _ = self.engine.send(EngineCommand::PlayNow(play));
        self.current_mood = None;
        self.current_streaming_item = Some(item.clone());
        let cover_key = format!("str:{}", item.id);
        if let Some(ref art) = item.artwork_url {
            self.covers.request_url(cover_key.clone(), art.clone());
            let bg_key = format!("bg:str:{}", item.id);
            self.covers.request_url_backdrop(bg_key.clone(), art.clone());
            self.fallback_backdrop_key = Some(bg_key);
        } else {
            self.fallback_backdrop_key = None;
        }
        self.preferred_backdrop_key = None;
        let clean_album = if item.meta.eq_ignore_ascii_case("MP3")
            || item.meta.to_lowercase().contains("itemprop=")
        {
            String::new()
        } else {
            item.meta.clone()
        };
        let subtitle = if !clean_album.is_empty() {
            format!("{} · {}", item.artist, clean_album)
        } else {
            format!("{} · {}", item.artist, item.source)
        };
        self.set_now_playing(NowPlayingMeta {
            title: item.title.clone(),
            artist: item.artist.clone(),
            album: clean_album,
            subtitle,
            badge: item.source.to_uppercase(),
            cover_key: item.artwork_url.as_ref().map(|_| cover_key),
            cover_fallback: item.title.clone(),
            art_url: item.artwork_url.clone(),
            is_live: false,
            is_remote: true,
        });
        self.schedule_settings_save();
        self.toast = format!("Streaming: {} — {}", item.artist, item.title);
    }

    fn start_scan(&mut self) {
        if self.scanning {
            return;
        }
        let dirs: Vec<PathBuf> = self
            .ui_settings
            .music_dirs
            .iter()
            .map(|s| PathBuf::from(s.trim()))
            .filter(|p| p.is_dir())
            .collect();
        if dirs.is_empty() {
            self.set_toast("Agrega al menos una carpeta válida de música");
            return;
        }
        self.scanning = true;
        self.set_toast(format!("Escaneando {} carpeta(s)…", dirs.len()));
        let db_path = self.db_path.clone();
        let tx = self.bg_tx.clone();
        thread::spawn(move || {
            let res = (|| -> anyhow::Result<(u64, u64, u128)> {
                let mut db = LibraryDb::open(&db_path)?;
                let _ = db.delete_tracks_outside_roots(&dirs);
                let mut added = 0u64;
                let mut skipped = 0u64;
                let mut elapsed = 0u128;
                for dir in &dirs {
                    let r = scan_directory(&mut db, dir, true)?;
                    added += r.added_or_updated;
                    skipped += r.skipped_unchanged;
                    elapsed += r.elapsed_ms;
                }
                Ok((added, skipped, elapsed))
            })();
            match res {
                Ok((added, skipped, elapsed_ms)) => {
                    let _ = tx.send(BgEvent::ScanDone {
                        added,
                        skipped,
                        elapsed_ms,
                        error: None,
                    });
                }
                Err(e) => {
                    let _ = tx.send(BgEvent::ScanDone {
                        added: 0,
                        skipped: 0,
                        elapsed_ms: 0,
                        error: Some(e.to_string()),
                    });
                }
            }
        });
    }

    fn start_replaygain_batch(&mut self) {
        if self.rg_running {
            return;
        }
        let Ok(targets) = self.db.tracks_for_replaygain(true, None) else {
            return;
        };
        if targets.is_empty() {
            self.toast = "Todas las canciones ya tienen ReplayGain 2.0".into();
            return;
        }
        let total = targets.len();
        self.rg_running = true;
        self.rg_done = 0;
        self.rg_saved = 0;
        self.rg_total = total;
        let cancel = Arc::new(AtomicBool::new(false));
        self.rg_cancel = Some(Arc::clone(&cancel));
        self.toast = format!("Analizando {total} canciones (guarda cada 25)…");

        let db_path = self.db_path.clone();
        let tx = self.bg_tx.clone();
        thread::spawn(move || {
            let workers = thread::available_parallelism()
                .map(|n| n.get().min(8))
                .unwrap_or(2)
                .max(1)
                .min(total);
            let cursor = AtomicUsize::new(0);
            let done = AtomicUsize::new(0);
            let errs = AtomicUsize::new(0);
            let (res_tx, res_rx) = mpsc::channel::<(i64, f64, f64)>();
            let targets_arc = Arc::new(targets);

            let mut saved = 0usize;
            let mut db_errors = 0usize;
            let mut batch: Vec<(i64, f64, f64)> = Vec::with_capacity(25);
            let mut db_opt = LibraryDb::open(&db_path).ok();
            let batch_size = if total < 50 { 1 } else { 25 };

            thread::scope(|s| {
                for _ in 0..workers {
                    let t_ref = Arc::clone(&targets_arc);
                    let c_ref = &cursor;
                    let d_ref = &done;
                    let e_ref = &errs;
                    let cancel_ref = &cancel;
                    let out = res_tx.clone();
                    s.spawn(move || {
                        loop {
                            if cancel_ref.load(Ordering::Relaxed) {
                                break;
                            }
                            let idx = c_ref.fetch_add(1, Ordering::Relaxed);
                            if idx >= total {
                                break;
                            }
                            let (id, p) = &t_ref[idx];
                            match measure_file_loudness(Path::new(p)) {
                                Ok(r) if r.replaygain_gain_db.is_finite() => {
                                    let peak = if r.true_peak_linear.is_finite()
                                        && r.true_peak_linear > 0.0
                                    {
                                        r.true_peak_linear
                                    } else {
                                        1.0
                                    };
                                    let _ = out.send((*id, r.replaygain_gain_db, peak));
                                }
                                _ => {
                                    e_ref.fetch_add(1, Ordering::Relaxed);
                                }
                            }
                            d_ref.fetch_add(1, Ordering::Relaxed);
                        }
                    });
                }
                drop(res_tx);

                for item in res_rx {
                    batch.push(item);
                    if batch.len() >= batch_size {
                        if let Some(ref mut db) = db_opt {
                            match db.update_replaygain_batch(&batch) {
                                Ok(n) => saved += n,
                                Err(_) => {
                                    db_errors += batch.len();
                                    cancel.store(true, Ordering::Relaxed);
                                }
                            }
                        } else {
                            db_errors += batch.len();
                            cancel.store(true, Ordering::Relaxed);
                        }
                        batch.clear();
                        let _ = tx.send(BgEvent::RgProgress {
                            done: done.load(Ordering::Relaxed),
                            total,
                            saved,
                        });
                    }
                }
            });

            if !batch.is_empty() {
                if let Some(ref mut db) = db_opt {
                    match db.update_replaygain_batch(&batch) {
                        Ok(n) => saved += n,
                        Err(_) => db_errors += batch.len(),
                    }
                } else {
                    db_errors += batch.len();
                }
            }
            let _ = tx.send(BgEvent::RgDone {
                saved,
                total,
                errors: errs.load(Ordering::Relaxed) + db_errors,
                canceled: cancel.load(Ordering::Relaxed),
            });
        });
    }

    fn drain_bg_events(&mut self) -> bool {
        let mut lyrics_changed = false;
        let mut events = Vec::new();
        if let Some(rx) = self.bg_rx.as_ref() {
            while let Ok(ev) = rx.try_recv() {
                events.push(ev);
            }
        }
        for ev in events {
            match ev {
                BgEvent::ScanDone {
                    added,
                    skipped,
                    elapsed_ms,
                    error,
                } => {
                    self.scanning = false;
                    if let Some(err) = error {
                        self.set_toast(format!("Error al escanear: {err}"));
                    } else {
                        self.reload_library_views(false);
                        self.request_home_covers();
                        self.refresh_suggested_playlists();
                        self.duplicates = None;
                        self.set_toast(format!(
                            "Escaneo listo ({elapsed_ms} ms): +{added} act., {skipped} sin cambios"
                        ));
                    }
                }
                BgEvent::RgProgress { done, total, saved } => {
                    self.rg_done = done;
                    self.rg_total = total;
                    self.rg_saved = saved;
                }
                BgEvent::RgDone {
                    saved,
                    total,
                    errors,
                    canceled,
                } => {
                    self.rg_running = false;
                    self.rg_cancel = None;
                    self.rg_saved = saved;
                    self.reload_library_views(false);
                    let msg = if canceled {
                        format!("ReplayGain detenido: {saved} guardadas ({errors} errores)")
                    } else {
                        format!("ReplayGain listo: {saved}/{total} ({errors} omitidas)")
                    };
                    self.set_toast(msg);
                }
                BgEvent::RadioLoaded { req_id, result } => {
                    if req_id != self.radio_req_id {
                        continue;
                    }
                    self.radio_loading = false;
                    match result {
                        Ok(stations) => {
                            for st in &stations {
                                if let Some(ref url) = st.artwork_url {
                                    self.covers
                                        .request_url(format!("rad:{}", st.id), url.clone());
                                }
                            }
                            self.radio_stations_raw = stations;
                            self.apply_radio_sort();
                            self.radio_error = None;
                        }
                        Err(e) => self.radio_error = Some(e),
                    }
                }
                BgEvent::StreamingLoaded { req_id, result } => {
                    if req_id != self.streaming_req_id {
                        continue;
                    }
                    self.streaming_loading = false;
                    match result {
                        Ok(items) => {
                            for it in &items {
                                if let Some(ref url) = it.artwork_url {
                                    self.covers
                                        .request_url(format!("str:{}", it.id), url.clone());
                                }
                            }
                            self.streaming_items_raw = items;
                            self.apply_stream_sort();
                            self.streaming_error = None;
                        }
                        Err(e) => self.streaming_error = Some(e),
                    }
                }
                BgEvent::RemoteAlbumLoaded {
                    req_id,
                    album,
                    result,
                } => {
                    if req_id != self.remote_album_req_id {
                        continue;
                    }
                    self.remote_album_loading = false;
                    match result {
                        Ok(tracks) => {
                            self.selected_remote_album = Some((album, tracks));
                        }
                        Err(e) => {
                            self.set_toast(format!("Error cargando álbum remoto: {e}"));
                        }
                    }
                }
                BgEvent::LyricsLoaded { req_id, result } => {
                    if req_id != self.lyrics_req_id {
                        continue;
                    }
                    self.lyrics_loading = false;
                    match result {
                        Ok(data) => {
                            if data.found {
                                self.lyrics_source_label = format!(
                                    "LRCLIB · {} — {}",
                                    data.matched_artist, data.matched_title
                                );
                            } else {
                                self.lyrics_source_label.clear();
                            }
                            self.lyrics_data = Some(data);
                            self.lyrics_error = None;
                            self.last_active_lyric_idx = None;
                            lyrics_changed = true;
                        }
                        Err(e) => {
                            self.lyrics_error = Some(e);
                        }
                    }
                }
                BgEvent::LyricsCandidatesLoaded { req_id, result } => {
                    if req_id != self.lyrics_candidates_req_id {
                        continue;
                    }
                    self.lyrics_candidates_loading = false;
                    match result {
                        Ok(list) => {
                            self.lyrics_candidates = list;
                            self.lyrics_candidates_error = None;
                        }
                        Err(e) => {
                            self.lyrics_candidates_error = Some(e);
                        }
                    }
                }
                BgEvent::RichInfoLoaded { req_id, info } => {
                    if req_id != self.rich_info_req_id {
                        continue;
                    }
                    self.rich_info_loading = false;
                    if let Some(ref url) = info.artist_image_url {
                        let norm = normalize_key_part(&info.artist_name);
                        self.covers
                            .request_url(format!("art:{norm}"), url.clone());
                        let bg_key = format!("bg:art:{norm}");
                        self.covers
                            .request_url_backdrop(bg_key.clone(), url.clone());
                        self.preferred_backdrop_key = Some(bg_key);
                    }
                    if let Some(ref url) = info.album_cover_url {
                        let alb_key = format!(
                            "alburl:{}::{}",
                            normalize_key_part(&info.artist_name),
                            normalize_key_part(&info.album_title)
                        );
                        self.covers.request_url(alb_key.clone(), url.clone());
                        if self.fallback_backdrop_key.is_none() {
                            let bg_key = format!("bg:{alb_key}");
                            self.covers
                                .request_url_backdrop(bg_key.clone(), url.clone());
                            self.fallback_backdrop_key = Some(bg_key);
                        }
                        if let Some(ref mut np) = self.now_playing
                            && np.cover_key.is_none()
                        {
                            np.cover_key = Some(alb_key);
                        }
                    }
                    self.rich_info = Some(info);
                }
                BgEvent::DiscoveryLoaded { req_id, data } => {
                    if req_id != self.discovery_req_id {
                        continue;
                    }
                    self.discovery_loading = false;
                    self.discovery = Some(data);
                }
                BgEvent::SuggestedPlaylistsReady { req_id, items } => {
                    if req_id != self.suggested_req_id {
                        continue;
                    }
                    self.suggested_playlists = items;
                }
                BgEvent::DuplicatesReady { req_id, report } => {
                    if req_id != self.duplicates_req_id {
                        continue;
                    }
                    self.duplicates = Some(report);
                }
                BgEvent::DownloadFinished {
                    id,
                    dest,
                    bytes,
                    indexed,
                    index_error,
                    cancelled,
                    error,
                } => {
                    let mut title_out = String::new();
                    if let Some(entry) = self.downloads.iter_mut().find(|d| d.id == id) {
                        title_out = entry.item.title.clone();
                        entry.bytes_done = bytes;
                        if cancelled {
                            entry.status = DownloadStatus::Cancelled;
                        } else if let Some(err) = error {
                            entry.status = DownloadStatus::Failed(err);
                        } else {
                            entry.status = DownloadStatus::Completed;
                            entry.dest_path = Some(PathBuf::from(&dest));
                            entry.indexed = indexed;
                            entry.index_error = index_error.clone();
                        }
                    }
                    self.pump_download_queue();
                    if cancelled {
                        self.set_toast(format!("Descarga cancelada: {title_out}"));
                    } else if let Some(err) = self
                        .downloads
                        .iter()
                        .find(|d| d.id == id)
                        .and_then(|d| match &d.status {
                            DownloadStatus::Failed(e) => Some(e.clone()),
                            _ => None,
                        })
                    {
                        self.set_toast(format!("Error descargando «{title_out}»: {err}"));
                    } else {
                        let mb = bytes as f64 / 1_048_576.0;
                        if indexed {
                            self.duplicates = None;
                            self.reload_library_views(false);
                            self.refresh_suggested_playlists();
                            self.set_toast(format!("Descargada e indexada ({mb:.1} MiB): {title_out}"));
                        } else if index_error.is_some() {
                            self.set_toast(format!("Descargada ({mb:.1} MiB), pendiente indexar: {title_out}"));
                        } else {
                            self.set_toast(format!("Descargada ({mb:.1} MiB): {title_out}"));
                        }
                    }
                }
                BgEvent::DownloadImported { id, result } => {
                    let mut title_out = String::new();
                    if let Some(entry) = self.downloads.iter_mut().find(|d| d.id == id) {
                        title_out = entry.item.title.clone();
                        entry.importing = false;
                        match result {
                            Ok(ref new_path) => {
                                entry.dest_path = Some(new_path.clone());
                                entry.indexed = true;
                                entry.index_error = None;
                            }
                            Err(ref e) => {
                                entry.index_error = Some(e.clone());
                            }
                        }
                    }
                    match result {
                        Ok(_) => {
                            self.duplicates = None;
                            self.reload_library_views(false);
                            self.refresh_suggested_playlists();
                            self.set_toast(format!("Importada a Biblioteca: {title_out}"));
                        }
                        Err(e) => {
                            self.set_toast(format!("Error importando «{title_out}»: {e}"));
                        }
                    }
                }
                BgEvent::BatchAlbumTracksResolved {
                    tracks,
                    albums_resolved,
                    albums_failed,
                    organize_in_library,
                } => {
                    let count = tracks.len();
                    for t in tracks {
                        self.enqueue_download_silent(t, organize_in_library);
                    }
                    self.pump_download_queue();
                    if albums_failed > 0 {
                        self.set_toast(format!(
                            "En cola: {count} canciones ({albums_resolved} álbumes; {albums_failed} con error)"
                        ));
                    } else {
                        self.set_toast(format!(
                            "En cola: {count} canciones de {albums_resolved} álbumes"
                        ));
                    }
                }
                BgEvent::CatalogLoaded {
                    req_id,
                    seeds,
                    result,
                } => {
                    if req_id != self.catalog_req_id {
                        continue;
                    }
                    self.catalog_loading = false;
                    self.catalog_rec_seeds = seeds;
                    match result {
                        Ok(data) => {
                            for a in &data.artists {
                                if let Some(ref u) = a.image_url {
                                    self.covers.request_url(format!("dzart:{}", a.id), u.clone());
                                }
                            }
                            for al in &data.albums {
                                if let Some(ref u) = al.cover_url {
                                    self.covers.request_url(format!("dzalb:{}", al.id), u.clone());
                                }
                            }
                            for pl in &data.playlists {
                                if let Some(ref u) = pl.cover_url {
                                    self.covers.request_url(format!("dzpl:{}", pl.id), u.clone());
                                }
                            }
                            self.catalog_data = Some(data);
                            self.catalog_error = None;
                        }
                        Err(e) => self.catalog_error = Some(e),
                    }
                }
                BgEvent::CatalogTracksResolved {
                    tracks,
                    failed,
                    organize_in_library,
                } => {
                    let count = tracks.len();
                    for t in tracks {
                        self.enqueue_download_silent(t, organize_in_library);
                    }
                    self.pump_download_queue();
                    if count == 0 {
                        self.set_toast("No se encontraron fuentes descargables para esta selección");
                    } else if failed > 0 {
                        self.set_toast(format!(
                            "En cola: {count} canciones ({failed} sin fuente directa)"
                        ));
                    } else {
                        self.set_toast(format!("En cola: {count} canciones desde Explorar"));
                    }
                }
                BgEvent::UpdateCheckFinished { result } => {
                    self.update_checking = false;
                    match result {
                        Ok(info) => {
                            if info.update_available {
                                self.update_status_msg = format!(
                                    "Nueva versión disponible: {} (actual: v{}).",
                                    info.tag, info.current_version
                                );
                                self.set_toast(format!("Actualización disponible: {}", info.tag));
                            } else {
                                self.update_status_msg = format!(
                                    "Ainsuca está al día (v{}). {}",
                                    info.current_version,
                                    if info.notes.trim().is_empty() {
                                        ""
                                    } else {
                                        info.notes.trim()
                                    }
                                );
                                self.set_toast("Ainsuca está al día");
                            }
                            self.update_info = Some(info);
                        }
                        Err(e) => {
                            self.update_status_msg = format!("Sin conexión o error consultando releases: {e}");
                        }
                    }
                }
                BgEvent::UpdateInstallFinished { version, result } => {
                    self.update_installing = false;
                    match result {
                        Ok(dir) => {
                            self.update_status_msg = format!(
                                "Actualizado a v{version} en {}. Reinicia Ainsuca para usar la nueva versión.",
                                dir.display()
                            );
                            self.set_toast(format!("Actualizado a v{version}. Reinicia la app."));
                        }
                        Err(e) => {
                            self.update_status_msg = format!("Error instalando actualización: {e}");
                            self.set_toast(format!("Error al actualizar: {e}"));
                        }
                    }
                }
                BgEvent::CatalogArtistLoaded { req_id, result } => {
                    if req_id != self.catalog_req_id {
                        continue;
                    }
                    self.catalog_loading = false;
                    match result {
                        Ok(detail) => {
                            if let Some(ref u) = detail.artist.image_url {
                                self.covers.request_url(format!("dzart:{}", detail.artist.id), u.clone());
                            }
                            for al in &detail.albums {
                                if let Some(ref u) = al.cover_url {
                                    self.covers.request_url(format!("dzalb:{}", al.id), u.clone());
                                }
                            }
                            self.catalog_artist_detail = Some(detail);
                            self.catalog_error = None;
                        }
                        Err(e) => self.catalog_error = Some(e),
                    }
                }
                BgEvent::CatalogAlbumLoaded { req_id, result } => {
                    if req_id != self.catalog_req_id {
                        continue;
                    }
                    self.catalog_loading = false;
                    match result {
                        Ok((alb, tracks)) => {
                            if let Some(ref u) = alb.cover_url {
                                self.covers.request_url(format!("dzalb:{}", alb.id), u.clone());
                            }
                            self.catalog_album_detail = Some((alb, tracks));
                            self.catalog_error = None;
                        }
                        Err(e) => self.catalog_error = Some(e),
                    }
                }
                BgEvent::CatalogPlaylistLoaded { req_id, result } => {
                    if req_id != self.catalog_req_id {
                        continue;
                    }
                    self.catalog_loading = false;
                    match result {
                        Ok(detail) => {
                            self.catalog_playlist_detail = Some(detail);
                            self.catalog_error = None;
                        }
                        Err(e) => self.catalog_error = Some(e),
                    }
                }
                BgEvent::ResolvedAudioReady {
                    title,
                    artist,
                    duration_hint_ms,
                    artwork_hint_url,
                    album_hint,
                    trace,
                    result,
                } => {
                    self.stream_resolving = false;
                    if !trace.is_empty() {
                        self.devtools.record_cat(
                            if result.is_ok() { "INFO" } else { "WARN" },
                            "resolver",
                            format!("{artist} — {title}: {}", trace.join(" | ")),
                        );
                    }
                    match result {
                        Ok(mut item) => {
                            if item.duration_ms.is_none() {
                                item.duration_ms = duration_hint_ms;
                            }
                            if item.artwork_url.is_none() {
                                item.artwork_url = artwork_hint_url;
                            }
                            if (item.meta.trim().is_empty() || item.meta.eq_ignore_ascii_case("MP3"))
                                && let Some(alb) = album_hint
                                && !alb.trim().is_empty()
                            {
                                item.meta = alb;
                            }
                            if item.meta.contains("Vista previa") {
                                self.set_toast(format!("{}: {artist} — {title}", t("stream.preview_warn")));
                            }
                            self.play_streaming_track(item);
                        }
                        Err(e) => {
                            self.devtools.record_cat(
                                "ERROR",
                                "resolver",
                                format!("sin audio para {artist} — {title}: {e}"),
                            );
                            self.set_toast(format!("No se encontró audio completo para {artist} — {title}"));
                        }
                    }
                }
            }
        }
        lyrics_changed
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Tick => {
                self.snap = self.engine.snapshot();
                for d in &mut self.downloads {
                    if d.is_active() {
                        let (done, total) = d.progress.snapshot();
                        d.bytes_done = done;
                        if total.is_some() {
                            d.bytes_total = total;
                        }
                    }
                }
                if self.snap.state == PlaybackState::Playing {
                    self.pulse_phase += 0.16;
                }
                if self.toast_ticks > 0 {
                    self.toast_ticks -= 1;
                }
                if self.splash_ticks > 0 {
                    self.splash_ticks -= 1;
                }
                if self.settings_dirty_ticks > 0 {
                    self.settings_dirty_ticks -= 1;
                    if self.settings_dirty_ticks == 0 {
                        self.flush_settings_and_session();
                    }
                }
                if self.search_dirty_ticks > 0 {
                    self.search_dirty_ticks -= 1;
                    if self.search_dirty_ticks == 0 {
                        self.selected_album = None;
                        self.reload_library_views(true);
                    }
                }
                if self.ignore_scroll_ticks > 0 {
                    self.ignore_scroll_ticks -= 1;
                }
                if self.lyrics_manual_hold_ticks > 0 {
                    self.lyrics_manual_hold_ticks -= 1;
                    if self.lyrics_manual_hold_ticks == 0 {
                        self.last_active_lyric_idx = None;
                    }
                }
                if self.snap.last_error != self.last_error_seen {
                    self.last_error_seen = self.snap.last_error.clone();
                    if let Some(ref err) = self.last_error_seen {
                        self.devtools.record_cat("ERROR", "audio", err.clone());
                        self.set_toast(format!("Audio: {err}"));
                    }
                }
                if self.snap.auto_transitions > self.last_transitions {
                    let delta = self.snap.auto_transitions - self.last_transitions;
                    self.last_transitions = self.snap.auto_transitions;
                    if !self.playing_remote {
                        for _ in 0..delta {
                            if let Some(t) = self.queue.advance().cloned() {
                                let _ = self.db.increment_play_count(t.id);
                                self.request_track_cover(&t);
                                self.request_backdrop_for_track(&t);
                                let rg_label = match (self.rg_enabled, t.rg_track_gain_db) {
                                    (true, Some(g)) => {
                                        format!("{} · RG {g:+.1} dB", t.format.to_uppercase())
                                    }
                                    _ => t.format.to_uppercase(),
                                };
                                self.set_now_playing(NowPlayingMeta {
                                    title: t.title.clone(),
                                    artist: t.artist.clone(),
                                    album: t.album.clone(),
                                    subtitle: format!("{} · {}", t.artist, t.album),
                                    badge: rg_label,
                                    cover_key: Some(format!("alb:{}::{}", t.artist, t.album)),
                                    cover_fallback: t.album.clone(),
                                    art_url: None,
                                    is_live: false,
                                    is_remote: false,
                                });
                            }
                        }
                        self.load_current_mood();
                        self.sync_upcoming();
                        self.schedule_settings_save();
                    }
                }
                if self.snap.eos_events > self.last_eos {
                    self.last_eos = self.snap.eos_events;
                    if self.playing_remote
                        && !self.snap.is_live
                        && !self.stream_resolving
                        && self.snap.last_error.is_none()
                        && !self.stream_queue.is_empty()
                    {
                        self.advance_stream_queue(true);
                    }
                }
                self.covers.poll();
                if self.drain_bg_events() {
                    self.last_active_lyric_idx = None;
                }
                let ext_task = self.drain_external_cmds();
                self.sync_mpris();
                let lyric_task = self.maybe_autoscroll_lyrics();
                return Task::batch([ext_task, lyric_task]);
            }
            Message::Navigate(page) => {
                if page != Page::NowPlaying {
                    self.prev_page = page;
                }
                self.page = page;
                match page {
                    Page::Home => self.request_home_covers(),
                    Page::Albums => self.request_visible_album_covers(),
                    Page::Duplicates if self.duplicates.is_none() => {
                        self.start_duplicates_scan();
                    }
                    Page::Radio if !self.radio_loaded_once => self.load_radio(),
                    Page::Streaming if self.extra_stream_mode == 1 && self.catalog_data.is_none() && !self.catalog_loading => {
                        self.load_catalog_explore();
                    }
                    Page::Streaming if !self.streaming_loaded_once => self.load_streaming(),
                    Page::NowPlaying if self.stage_mode == StageMode::Lyrics => {
                        self.ensure_lyrics_loaded(false);
                        self.last_active_lyric_idx = None;
                        return self.maybe_autoscroll_lyrics();
                    }
                    _ => {}
                }
            }
            Message::OpenNowPlaying => {
                if self.page == Page::NowPlaying {
                    self.page = self.prev_page;
                } else {
                    self.prev_page = self.page;
                    self.page = Page::NowPlaying;
                    if self.stage_mode == StageMode::Lyrics {
                        self.ensure_lyrics_loaded(false);
                        self.last_active_lyric_idx = None;
                        return self.maybe_autoscroll_lyrics();
                    }
                }
            }
            Message::OpenLyrics => {
                if self.page != Page::NowPlaying {
                    self.prev_page = self.page;
                    self.page = Page::NowPlaying;
                }
                self.stage_mode = StageMode::Lyrics;
                self.ensure_lyrics_loaded(false);
                self.last_active_lyric_idx = None;
                return self.maybe_autoscroll_lyrics();
            }
            Message::SetStageMode(mode) => {
                self.stage_mode = mode;
                if mode == StageMode::Lyrics {
                    self.ensure_lyrics_loaded(false);
                    self.last_active_lyric_idx = None;
                    return self.maybe_autoscroll_lyrics();
                }
            }
            Message::RetryLyrics => self.ensure_lyrics_loaded(true),
            Message::ToggleLyricsSearch => {
                self.lyrics_search_open = !self.lyrics_search_open;
                if self.lyrics_search_open {
                    self.lyrics_editing = false;
                    if self.lyrics_search_query.is_empty()
                        && let Some(np) = &self.now_playing
                    {
                        self.lyrics_search_query = format!("{} {}", np.artist, np.title);
                    }
                    if self.lyrics_candidates.is_empty() {
                        self.start_lyrics_search();
                    }
                }
            }
            Message::LyricsSearchChanged(q) => self.lyrics_search_query = q,
            Message::SubmitLyricsSearch => self.start_lyrics_search(),
            Message::PickLyricsCandidate(cand) => {
                let raw = if !cand.raw_lrc.trim().is_empty() {
                    cand.raw_lrc.clone()
                } else if !cand.cues.is_empty() {
                    format_lrc(&cand.cues)
                } else {
                    cand.plain_lines.join("\n")
                };
                self.lyrics_offset_ms = 0;
                self.lyrics_source_label = format!(
                    "LRCLIB (elegida) · {} — {}",
                    cand.matched_artist, cand.matched_title
                );
                self.persist_current_lyrics(&raw, "lrclib-manual");
                self.lyrics_data = Some(cand);
                self.lyrics_error = None;
                self.lyrics_search_open = false;
                self.last_active_lyric_idx = None;
                self.toast = "Letra guardada para esta canción".into();
                return self.maybe_autoscroll_lyrics();
            }
            Message::ToggleLyricsEdit => {
                self.lyrics_editing = !self.lyrics_editing;
                if self.lyrics_editing {
                    self.lyrics_search_open = false;
                    let seed = self.current_lyrics_raw_text();
                    self.lyrics_editor_content = text_editor::Content::with_text(&seed);
                } else {
                    self.last_active_lyric_idx = None;
                    return self.maybe_autoscroll_lyrics();
                }
            }
            Message::LyricsEditorAction(action) => {
                self.lyrics_editor_content.perform(action);
            }
            Message::StampLyricTime => {
                let cur_line = self.lyrics_editor_content.cursor().position.line;
                let text_now = self.lyrics_editor_content.text();
                let mut lines: Vec<String> = text_now.split('\n').map(ToString::to_string).collect();
                if cur_line < lines.len() {
                    let body = strip_leading_lrc_tags(&lines[cur_line]).to_string();
                    let compensated_ms =
                        (self.snap.position_ms as i64 - self.lyrics_offset_ms).max(0) as u64;
                    let ts = format_lrc_timestamp(compensated_ms);
                    lines[cur_line] = format!("{ts} {body}");
                    let next_line = (cur_line + 1).min(lines.len().saturating_sub(1));
                    self.lyrics_editor_content = text_editor::Content::with_text(&lines.join("\n"));
                    self.lyrics_editor_content.move_to(text_editor::Cursor {
                        position: text_editor::Position {
                            line: next_line,
                            column: 0,
                        },
                        selection: None,
                    });
                }
            }
            Message::SaveLyrics => {
                let raw = self.lyrics_editor_content.text();
                if raw.trim().is_empty() {
                    self.set_toast("La letra no puede estar vacía");
                    return Task::none();
                }
                let (title, artist) = self
                    .now_playing
                    .as_ref()
                    .map(|n| (n.title.clone(), n.artist.clone()))
                    .unwrap_or_default();
                let parsed = lyrics_from_raw_text(&raw, &title, &artist);
                self.persist_current_lyrics(&raw, "user");
                self.lyrics_data = Some(parsed);
                self.lyrics_source_label = "Guardada".into();
                self.lyrics_error = None;
                self.lyrics_editing = false;
                self.confirm_reset_lyrics = false;
                self.last_active_lyric_idx = None;
                self.set_toast("Letra y tiempos guardados localmente");
                return self.maybe_autoscroll_lyrics();
            }
            Message::ResetSavedLyrics => {
                self.confirm_reset_lyrics = true;
            }
            Message::CancelResetLyrics => {
                self.confirm_reset_lyrics = false;
            }
            Message::ConfirmResetSavedLyrics => {
                self.confirm_reset_lyrics = false;
                if let Some(np) = &self.now_playing {
                    let key = lyrics_track_key(&np.artist, &np.title);
                    if let Err(e) = self.db.delete_lyrics(&key) {
                        self.set_toast(format!("Error eliminando letra guardada: {e}"));
                        return Task::none();
                    }
                }
                self.lyrics_is_saved = false;
                self.lyrics_offset_ms = 0;
                self.lyrics_editing = false;
                self.lyrics_search_open = false;
                self.ensure_lyrics_loaded(true);
                self.set_toast("Restableciendo letra desde LRCLIB…");
            }
            Message::AdjustLyricsOffset(delta_ms) => {
                let prev = self.lyrics_offset_ms;
                if delta_ms == 0 {
                    self.lyrics_offset_ms = 0;
                } else {
                    self.lyrics_offset_ms = (self.lyrics_offset_ms + delta_ms).clamp(-15_000, 15_000);
                }
                if self.lyrics_offset_ms != prev {
                    let raw = self.current_lyrics_raw_text();
                    if !raw.is_empty() {
                        let src = if self.lyrics_source_label.contains("elegida") {
                            "lrclib-manual"
                        } else {
                            "user"
                        };
                        self.persist_current_lyrics(&raw, src);
                    }
                }
                self.last_active_lyric_idx = None;
                return self.maybe_autoscroll_lyrics();
            }
            Message::ToggleInfoDrawer => {
                self.show_info_drawer = !self.show_info_drawer;
                if self.show_info_drawer && self.rich_info.is_none() && !self.rich_info_loading {
                    self.ensure_rich_info_loaded(true);
                }
                self.last_active_lyric_idx = None;
                return self.maybe_autoscroll_lyrics();
            }
            Message::RetryRichInfo => self.ensure_rich_info_loaded(true),
            Message::WindowResized(sz) => {
                self.window_size = sz;
                if sz.width < 700.0 && (self.lyrics_viewport_h - 420.0).abs() < 1.0 {
                    self.lyrics_viewport_h = 300.0;
                } else if sz.width >= 700.0 && (self.lyrics_viewport_h - 300.0).abs() < 1.0 {
                    self.lyrics_viewport_h = 420.0;
                }
                self.last_active_lyric_idx = None;
                return self.maybe_autoscroll_lyrics();
            }
            Message::LyricsScrolled(vp) => {
                let h = vp.bounds().height;
                if h > 60.0 {
                    self.lyrics_viewport_h = h;
                }
                if self.ignore_scroll_ticks > 0 {
                    return Task::none();
                }
                let y = vp.absolute_offset().y;
                if (y - self.last_auto_scroll_y).abs() > 48.0 {
                    self.lyrics_manual_hold_ticks = 60; // ~4 s respetando scroll manual
                }
            }
            Message::SetLanguage(lang) => {
                self.ui_settings.language = lang;
                i18n::set_lang_pref(lang);
                self.schedule_settings_save();
            }
            Message::SetThemePreset(p) => {
                self.ui_settings.theme_preset = p;
                theme::apply_settings(&self.ui_settings);
                self.schedule_settings_save();
            }
            Message::SetAccentPreset(a) => {
                self.ui_settings.accent_preset = a;
                theme::apply_settings(&self.ui_settings);
                self.schedule_settings_save();
            }
            Message::SetCardStyle(c) => {
                self.ui_settings.card_style = c;
                theme::apply_settings(&self.ui_settings);
                self.schedule_settings_save();
            }
            Message::SetCornerRadius(r) => {
                self.ui_settings.corner_radius = r;
                theme::apply_settings(&self.ui_settings);
                self.schedule_settings_save();
            }
            Message::SetFontScale(v) => {
                self.ui_settings.font_scale = v.clamp(0.88, 1.25);
                theme::apply_settings(&self.ui_settings);
                self.schedule_settings_save();
                self.last_active_lyric_idx = None;
            }
            Message::SetBackdropDarkness(v) => {
                self.ui_settings.backdrop_darkness = v.clamp(0.35, 0.96);
                self.schedule_settings_save();
            }
            Message::SetHaloIntensity(v) => {
                self.ui_settings.halo_intensity = v.clamp(0.0, 1.0);
                theme::apply_settings(&self.ui_settings);
                self.schedule_settings_save();
            }
            Message::ToggleBackdropEnabled => {
                self.ui_settings.backdrop_enabled = !self.ui_settings.backdrop_enabled;
                if self.ui_settings.backdrop_enabled
                    && self.rich_info.is_none()
                    && !self.rich_info_loading
                {
                    self.ensure_rich_info_loaded(false);
                }
                self.schedule_settings_save();
            }
            Message::ResetAppearance => {
                self.ui_settings.reset_appearance();
                theme::apply_settings(&self.ui_settings);
                self.schedule_settings_save();
                self.last_active_lyric_idx = None;
                self.set_toast("Apariencia restablecida");
            }
            Message::DownloadsPathChanged(p) => {
                self.ui_settings.downloads_dir = p;
                self.schedule_settings_save();
            }
            Message::SetAlbumSort(s) => {
                self.album_sort = s;
                self.reload_library_views(true);
            }
            Message::SetAlbumFilter(f) => {
                self.album_filter = f;
                self.reload_library_views(true);
            }
            Message::SetTrackSort(s) => {
                self.track_sort = s;
                self.reload_library_views(true);
            }
            Message::SetTrackFilter(f) => {
                self.track_filter = f;
                self.reload_library_views(true);
            }
            Message::SetArtistSort(s) => {
                self.artist_sort = s;
                self.reload_library_views(true);
            }
            Message::SetRadioSort(s) => {
                self.radio_sort = s;
                self.apply_radio_sort();
            }
            Message::SetStreamFilter(f) => self.stream_filter = f,
            Message::SetStreamSort(s) => {
                self.stream_sort = s;
                self.apply_stream_sort();
            }
            Message::SetQueueTab(tab) => {
                self.queue_tab = tab;
                match tab {
                    QueueTab::Playlists => self.reload_playlists(false),
                    QueueTab::Suggested if self.suggested_playlists.is_empty() => {
                        self.refresh_suggested_playlists();
                    }
                    _ => {}
                }
            }
            Message::NewPlaylistNameChanged(s) => self.new_playlist_name = s,
            Message::QueueSaveNameChanged(s) => self.queue_save_name = s,
            Message::PickerPlaylistNameChanged(s) => self.picker_playlist_name = s,
            Message::CreatePlaylist => {
                let raw = self.new_playlist_name.trim().to_string();
                if raw.is_empty() {
                    self.set_toast("Escribe un nombre para la playlist");
                } else {
                    let name = self.unique_playlist_name(&raw);
                    match self.db.create_playlist(&name, None) {
                        Ok(pid) => {
                            self.new_playlist_name.clear();
                            self.selected_playlist_id = Some(pid);
                            self.confirm_delete_playlist = None;
                            self.playlist_export_path = self.default_export_path(&name);
                            self.reload_playlists(true);
                            self.set_toast(format!("Playlist creada: {name}"));
                        }
                        Err(e) => self.set_toast(format!("No se pudo crear: {e}")),
                    }
                }
            }
            Message::SaveQueueAsPlaylist => {
                let items = self.queue.ordered_items();
                if items.is_empty() {
                    self.set_toast("La cola está vacía");
                } else {
                    let base = if self.queue_save_name.trim().is_empty() {
                        "Cola guardada".to_string()
                    } else {
                        self.queue_save_name.trim().to_string()
                    };
                    let name = self.unique_playlist_name(&base);
                    match self.db.create_playlist(&name, Some("Guardada desde la cola")) {
                        Ok(pid) => {
                            let ids: Vec<i64> = items.into_iter().map(|t| t.id).collect();
                            if let Err(e) = self.db.add_tracks_to_playlist(pid, &ids) {
                                self.set_toast(format!("Error añadiendo pistas: {e}"));
                            } else {
                                self.set_toast(format!("Cola guardada en «{name}»"));
                            }
                            self.queue_save_name.clear();
                            self.selected_playlist_id = Some(pid);
                            self.confirm_delete_playlist = None;
                            self.playlist_export_path = self.default_export_path(&name);
                            self.reload_playlists(true);
                            self.queue_tab = QueueTab::Playlists;
                        }
                        Err(e) => self.set_toast(format!("Error guardando playlist: {e}")),
                    }
                }
            }
            Message::SelectPlaylist(pid) => {
                self.selected_playlist_id = Some(pid);
                self.confirm_delete_playlist = None;
                self.playlist_export_path.clear();
                self.playlist_add_query.clear();
                self.playlist_add_results.clear();
                self.reload_playlists(true);
            }
            Message::RenamePlaylistInputChanged(s) => self.rename_playlist_input = s,
            Message::RenameSelectedPlaylist => {
                if let Some(pid) = self.selected_playlist_id {
                    let new_name = self.rename_playlist_input.trim().to_string();
                    if !new_name.is_empty() {
                        match self.db.rename_playlist(pid, &new_name) {
                            Ok(()) => {
                                self.playlist_export_path = self.default_export_path(&new_name);
                                self.reload_playlists(true);
                                self.set_toast(format!("Renombrada a «{new_name}»"));
                            }
                            Err(e) => self.set_toast(format!("Error renombrando: {e}")),
                        }
                    }
                }
            }
            Message::RequestDeletePlaylist(pid) => {
                self.confirm_delete_playlist = if self.confirm_delete_playlist == Some(pid) {
                    None
                } else {
                    Some(pid)
                };
            }
            Message::CancelDeletePlaylist => {
                self.confirm_delete_playlist = None;
            }
            Message::DeleteSelectedPlaylist => {
                if let Some(pid) = self.selected_playlist_id {
                    match self.db.delete_playlist(pid) {
                        Ok(()) => {
                            self.selected_playlist_id = None;
                            self.selected_playlist_tracks.clear();
                            self.rename_playlist_input.clear();
                            self.playlist_add_query.clear();
                            self.playlist_add_results.clear();
                            self.playlist_export_path.clear();
                            self.confirm_delete_playlist = None;
                            self.reload_playlists(true);
                            self.set_toast("Playlist eliminada");
                        }
                        Err(e) => self.set_toast(format!("Error eliminando playlist: {e}")),
                    }
                }
            }
            Message::PlaySelectedPlaylist => {
                let items = self.selected_playlist_tracks.clone();
                self.play_collection(items, 0);
            }
            Message::EnqueueSelectedPlaylist => {
                let n = self.selected_playlist_tracks.len();
                self.queue
                    .extend(self.selected_playlist_tracks.iter().cloned());
                self.sync_upcoming();
                self.set_toast(format!("{n} canciones añadidas a la cola"));
            }
            Message::PlayPlaylistFrom(idx) => {
                let items = self.selected_playlist_tracks.clone();
                self.play_collection(items, idx);
            }
            Message::MovePlaylistTrackUp(idx) => {
                if let Some(pid) = self.selected_playlist_id
                    && idx > 0
                {
                    if let Err(e) = self.db.move_track_in_playlist(pid, idx, idx - 1) {
                        self.set_toast(format!("Error moviendo canción: {e}"));
                    }
                    self.reload_playlists(false);
                }
            }
            Message::MovePlaylistTrackDown(idx) => {
                if let Some(pid) = self.selected_playlist_id
                    && idx + 1 < self.selected_playlist_tracks.len()
                {
                    if let Err(e) = self.db.move_track_in_playlist(pid, idx, idx + 1) {
                        self.set_toast(format!("Error moviendo canción: {e}"));
                    }
                    self.reload_playlists(false);
                }
            }
            Message::RemovePlaylistTrack(idx) => {
                if let Some(pid) = self.selected_playlist_id {
                    if let Err(e) = self.db.remove_track_from_playlist(pid, idx) {
                        self.set_toast(format!("Error quitando canción: {e}"));
                    }
                    self.reload_playlists(false);
                }
            }
            Message::PlaylistAddQueryChanged(q) => {
                self.playlist_add_query = q.clone();
                if q.trim().is_empty() {
                    self.playlist_add_results.clear();
                } else {
                    self.playlist_add_results = self.db.search(q.trim(), 8).unwrap_or_default();
                }
            }
            Message::AddTrackToSelectedPlaylist(tid) => {
                if let Some(pid) = self.selected_playlist_id {
                    match self.db.add_track_to_playlist(pid, tid) {
                        Ok(true) => {
                            self.reload_playlists(false);
                            self.set_toast("Canción añadida a la playlist");
                        }
                        Ok(false) => {
                            self.set_toast("Esa canción ya está en la playlist");
                        }
                        Err(e) => self.set_toast(format!("Error añadiendo canción: {e}")),
                    }
                }
            }
            Message::PlaylistImportPathChanged(p) => self.playlist_import_path = p,
            Message::ImportPlaylistFile => {
                let path = PathBuf::from(self.playlist_import_path.trim());
                if !path.is_file() {
                    self.set_toast("El archivo de playlist no existe");
                } else {
                    let all = self.db.list_tracks(None).unwrap_or_default();
                    match import_playlist_file(&path, &all) {
                        Ok(imp) => {
                            let pl_name = self.unique_playlist_name(&imp.name);
                            match self.db.create_playlist(&pl_name, Some("Importada")) {
                                Ok(pid) => {
                                    if let Err(e) =
                                        self.db.add_tracks_to_playlist(pid, &imp.track_ids)
                                    {
                                        self.set_toast(format!("Error añadiendo pistas: {e}"));
                                    } else {
                                        self.set_toast(format!(
                                            "Importada «{pl_name}»: {} pistas ({} omitidas)",
                                            imp.track_ids.len(),
                                            imp.skipped
                                        ));
                                    }
                                    self.selected_playlist_id = Some(pid);
                                    self.confirm_delete_playlist = None;
                                    self.playlist_import_path.clear();
                                    self.playlist_export_path = self.default_export_path(&pl_name);
                                    self.reload_playlists(true);
                                }
                                Err(e) => self.set_toast(format!("Error creando playlist: {e}")),
                            }
                        }
                        Err(e) => self.set_toast(format!("Error importando archivo: {e}")),
                    }
                }
            }
            Message::PlaylistExportPathChanged(p) => self.playlist_export_path = p,
            Message::ExportSelectedPlaylist => {
                if let Some(pid) = self.selected_playlist_id
                    && let Some(pl) = self.playlists.iter().find(|p| p.id == pid)
                {
                    let out_path = if self.playlist_export_path.trim().is_empty() {
                        PathBuf::from(self.default_export_path(&pl.name))
                    } else {
                        PathBuf::from(self.playlist_export_path.trim())
                    };
                    match export_playlist_m3u8(&out_path, &pl.name, &self.selected_playlist_tracks) {
                        Ok(()) => {
                            self.set_toast(format!("Exportada a {}", out_path.display()));
                        }
                        Err(e) => self.set_toast(format!("Error exportando M3U8: {e}")),
                    }
                }
            }
            Message::OpenPlaylistPicker(track) => {
                self.playlist_picker_track = Some(track);
                self.picker_playlist_name.clear();
                self.reload_playlists(false);
            }
            Message::ClosePlaylistPicker => self.playlist_picker_track = None,
            Message::PickPlaylistForTrack(pid) => {
                if let Some(t) = self.playlist_picker_track.take() {
                    match self.db.add_track_to_playlist(pid, t.id) {
                        Ok(true) => {
                            self.reload_playlists(false);
                            self.set_toast(format!("Añadida «{}» a playlist", t.title));
                        }
                        Ok(false) => {
                            self.set_toast(format!("«{}» ya estaba en esa playlist", t.title));
                        }
                        Err(e) => self.set_toast(format!("Error añadiendo canción: {e}")),
                    }
                }
            }
            Message::CreatePlaylistWithPickedTrack => {
                let raw = self.picker_playlist_name.trim().to_string();
                if let Some(t) = self.playlist_picker_track.clone()
                    && !raw.is_empty()
                {
                    let name = self.unique_playlist_name(&raw);
                    match self.db.create_playlist(&name, None) {
                        Ok(pid) => {
                            if let Err(e) = self.db.add_track_to_playlist(pid, t.id) {
                                self.set_toast(format!("Error añadiendo canción: {e}"));
                            } else {
                                self.set_toast(format!("Creada «{name}» con «{}»", t.title));
                            }
                            self.picker_playlist_name.clear();
                            self.playlist_picker_track = None;
                            self.reload_playlists(false);
                        }
                        Err(e) => self.set_toast(format!("Error creando playlist: {e}")),
                    }
                }
            }
            Message::RefreshSuggestedPlaylists => {
                self.refresh_suggested_playlists();
                self.set_toast("Actualizando playlists sugeridas…");
            }
            Message::PlaySuggestedPlaylist(idx) => {
                if let Some(sp) = self.suggested_playlists.get(idx).cloned() {
                    self.play_collection(sp.tracks, 0);
                }
            }
            Message::EnqueueSuggestedPlaylist(idx) => {
                if let Some(sp) = self.suggested_playlists.get(idx) {
                    self.queue.extend(sp.tracks.iter().cloned());
                    self.sync_upcoming();
                    self.set_toast(format!("Sugerida añadida a cola: {}", sp.name));
                }
            }
            Message::SaveSuggestedPlaylist(idx) => {
                if let Some(sp) = self.suggested_playlists.get(idx).cloned() {
                    let name = self.unique_playlist_name(&sp.name);
                    match self.db.create_playlist(&name, Some(&sp.reason)) {
                        Ok(pid) => {
                            let ids: Vec<i64> = sp.tracks.iter().map(|t| t.id).collect();
                            if let Err(e) = self.db.add_tracks_to_playlist(pid, &ids) {
                                self.set_toast(format!("Error guardando pistas: {e}"));
                            } else {
                                self.set_toast(format!("Guardada «{name}»"));
                            }
                            self.selected_playlist_id = Some(pid);
                            self.confirm_delete_playlist = None;
                            self.playlist_export_path = self.default_export_path(&name);
                            self.reload_playlists(true);
                            self.queue_tab = QueueTab::Playlists;
                        }
                        Err(e) => self.set_toast(format!("Error creando playlist: {e}")),
                    }
                }
            }
            Message::ToggleDiscovery => {
                self.show_discovery = !self.show_discovery;
                if self.show_discovery && self.discovery.is_none() && !self.discovery_loading {
                    self.start_discovery();
                }
            }
            Message::RefreshDiscovery => self.start_discovery(),
            Message::SearchInStreaming(q) => {
                self.streaming_source = StreamingSource::MusicMp3;
                self.stream_filter = StreamFilter::All;
                self.streaming_query = q;
                self.show_discovery = false;
                self.prev_page = Page::Streaming;
                self.page = Page::Streaming;
                self.load_streaming();
            }
            Message::OpenDownloadModal(item) => {
                self.pending_catalog_download = None;
                self.download_modal_items = vec![item];
            }
            Message::OpenBatchDownloadModal(items) => {
                if !items.is_empty() {
                    self.pending_catalog_download = None;
                    self.download_modal_items = items;
                }
            }
            Message::CloseDownloadModal => {
                self.download_modal_items.clear();
                self.pending_catalog_download = None;
            }
            Message::ConfirmDownload {
                organize_in_library,
            } => {
                if let Some(pending) = self.pending_catalog_download.take() {
                    self.download_modal_items.clear();
                    self.start_catalog_download(pending, organize_in_library);
                } else {
                    let items = std::mem::take(&mut self.download_modal_items);
                    if !items.is_empty() {
                        self.start_download_batch(items, organize_in_library);
                        self.stream_select_mode = false;
                        self.selected_stream_ids.clear();
                    }
                }
            }
            Message::ToggleStreamSelectMode => {
                self.stream_select_mode = !self.stream_select_mode;
                if !self.stream_select_mode {
                    self.selected_stream_ids.clear();
                }
            }
            Message::ToggleSelectStreamItem(id) => {
                if !self.selected_stream_ids.remove(&id) {
                    self.selected_stream_ids.insert(id);
                }
            }
            Message::SelectAllVisibleStreamItems => {
                if let Some((_alb, tracks)) = &self.selected_remote_album {
                    for t in tracks {
                        self.selected_stream_ids.insert(t.id.clone());
                    }
                } else {
                    let ids: Vec<String> = self
                        .filtered_streaming_items()
                        .into_iter()
                        .map(|it| it.id.clone())
                        .collect();
                    for id in ids {
                        self.selected_stream_ids.insert(id);
                    }
                }
            }
            Message::ClearStreamSelection => {
                self.selected_stream_ids.clear();
            }
            Message::DownloadSelectedStreamItems => {
                let picked: Vec<StreamingItem> = if let Some((_alb, tracks)) = &self.selected_remote_album {
                    tracks
                        .iter()
                        .filter(|t| self.selected_stream_ids.contains(&t.id))
                        .cloned()
                        .collect()
                } else {
                    self.streaming_items
                        .iter()
                        .filter(|it| self.selected_stream_ids.contains(&it.id))
                        .cloned()
                        .collect()
                };
                if picked.is_empty() {
                    self.set_toast("Selecciona al menos una canción o álbum");
                } else {
                    self.download_modal_items = picked;
                }
            }
            Message::OpenDownloadsQueue => {
                self.download_modal_items.clear();
                self.page = Page::Queue;
                self.queue_tab = QueueTab::Downloads;
            }
            Message::CancelDownload(id) => {
                let mut cancelled_queued = false;
                if let Some(entry) = self.downloads.iter_mut().find(|d| d.id == id) {
                    entry.cancel_flag.store(true, Ordering::Relaxed);
                    if matches!(entry.status, DownloadStatus::Queued) {
                        entry.status = DownloadStatus::Cancelled;
                        cancelled_queued = true;
                    }
                }
                if cancelled_queued {
                    self.set_toast("Descarga quitada de la cola");
                }
            }
            Message::RetryDownload(id) => {
                if let Some(entry) = self.downloads.iter_mut().find(|d| d.id == id)
                    && matches!(
                        entry.status,
                        DownloadStatus::Failed(_) | DownloadStatus::Cancelled
                    )
                {
                    entry.status = DownloadStatus::Queued;
                    entry.bytes_done = 0;
                    entry.bytes_total = None;
                    entry.index_error = None;
                }
                self.pump_download_queue();
            }
            Message::RemoveDownload(id) => {
                self.downloads.retain(|d| d.id != id);
            }
            Message::ClearFinishedDownloads => {
                self.downloads.retain(|d| !d.is_finished());
            }
            Message::RetryFailedDownloads => {
                for entry in &mut self.downloads {
                    if matches!(
                        entry.status,
                        DownloadStatus::Failed(_) | DownloadStatus::Cancelled
                    ) {
                        entry.status = DownloadStatus::Queued;
                        entry.bytes_done = 0;
                        entry.bytes_total = None;
                        entry.index_error = None;
                    }
                }
                self.pump_download_queue();
            }
            Message::PlayDownloadedTrack(id) => {
                if let Some(entry) = self.downloads.iter().find(|d| d.id == id)
                    && let Some(ref p) = entry.dest_path
                {
                    let p_str = p.to_string_lossy().into_owned();
                    if let Ok(Some(track)) = self.db.get_track_by_path(&p_str) {
                        self.play_collection(vec![track], 0);
                    } else if p.is_file() {
                        let synth = Track {
                            id: 0,
                            path: p_str,
                            title: entry.item.title.clone(),
                            artist: entry.item.artist.clone(),
                            album: album_folder_for_item(&entry.item),
                            album_artist: None,
                            genre: None,
                            year: None,
                            track_number: None,
                            disc_number: None,
                            duration_ms: entry.item.duration_ms.unwrap_or(0),
                            bitrate_kbps: None,
                            sample_rate_hz: None,
                            channels: None,
                            format: p
                                .extension()
                                .and_then(|e| e.to_str())
                                .unwrap_or("mp3")
                                .to_ascii_uppercase(),
                            file_size: entry.bytes_done,
                            mtime_secs: 0,
                            has_embedded_cover: false,
                            cover_path: None,
                            mood_path: None,
                            rg_track_gain_db: None,
                            rg_track_peak: None,
                            rg_album_gain_db: None,
                            rg_album_peak: None,
                            play_count: 0,
                            rating: 0,
                        };
                        self.play_collection(vec![synth], 0);
                    } else {
                        self.set_toast("El archivo descargado ya no existe en disco");
                    }
                }
            }
            Message::ImportDownloadToLibrary(id) => {
                let Some(music_dir) = self.primary_music_dir() else {
                    self.set_toast("Configura tu carpeta de música en Ajustes primero");
                    return Task::none();
                };
                if let Some(entry) = self.downloads.iter_mut().find(|d| d.id == id)
                    && let Some(src) = entry.dest_path.clone()
                    && !entry.importing
                {
                    entry.importing = true;
                    entry.index_error = None;
                    let item = entry.item.clone();
                    let db_path = self.db_path.clone();
                    let tx = self.bg_tx.clone();
                    thread::spawn(move || {
                        let result = import_file_into_library(&src, &music_dir, &item, &db_path);
                        let _ = tx.send(BgEvent::DownloadImported { id, result });
                    });
                }
            }
            Message::SeekMs(ms) => {
                if !self.snap.is_live {
                    let _ = self.engine.send(EngineCommand::SeekMs(ms));
                    self.snap.position_ms = ms;
                    if let Some(ref m) = self.mpris {
                        m.emit_seeked(ms);
                    }
                    self.lyrics_manual_hold_ticks = 0;
                    self.last_active_lyric_idx = None;
                    return self.maybe_autoscroll_lyrics();
                }
            }
            Message::SearchChanged(q) => match self.page {
                Page::Radio => self.radio_query = q,
                Page::Streaming => self.streaming_query = q,
                _ => {
                    self.search_query = q;
                    self.search_dirty_ticks = 3;
                }
            },
            Message::SubmitSearch => match self.page {
                Page::Radio => self.load_radio(),
                Page::Streaming => match self.extra_stream_mode {
                    1 => self.load_catalog_explore(),
                    2 | 3 => self.load_extra_streaming(self.extra_stream_mode),
                    _ => self.load_streaming(),
                },
                _ => {
                    self.search_dirty_ticks = 0;
                    self.selected_album = None;
                    self.reload_library_views(true);
                }
            },
            Message::AlbumsScrolled(vp) => {
                if self.albums_visible < self.albums.len() && vp.relative_offset().y >= 0.80 {
                    self.albums_visible =
                        (self.albums_visible + ALBUMS_SCROLL_STEP).min(self.albums.len());
                    self.request_visible_album_covers();
                }
            }
            Message::TracksScrolled(vp) => {
                if self.tracks_visible < self.tracks.len() && vp.relative_offset().y >= 0.80 {
                    self.tracks_visible =
                        (self.tracks_visible + TRACKS_SCROLL_STEP).min(self.tracks.len());
                }
            }
            Message::OpenAlbum { album, artist } => {
                if let Some(summary) = self
                    .albums
                    .iter()
                    .find(|a| a.album == album && a.artist == artist)
                    .cloned()
                {
                    let tracks = self
                        .db
                        .list_tracks_by_album(&album, &artist)
                        .unwrap_or_default();
                    self.covers.request_local(
                        Self::album_cover_key(&summary),
                        PathBuf::from(&summary.representative_path),
                        summary.cover_path.clone(),
                    );
                    self.selected_album = Some((summary, tracks));
                    self.page = Page::Albums;
                }
            }
            Message::CloseAlbum => self.selected_album = None,
            Message::PlayAlbum => {
                if let Some((_, tracks)) = &self.selected_album {
                    self.play_collection(tracks.clone(), 0);
                }
            }
            Message::EnqueueAlbum => {
                if let Some((alb, tracks)) = &self.selected_album {
                    self.queue.extend(tracks.iter().cloned());
                    self.sync_upcoming();
                    self.toast = format!("Álbum añadido a la cola: {}", alb.album);
                }
            }
            Message::CycleHero => {
                let len = self.home_showcase_albums().len();
                if len > 0 {
                    self.hero_index = (self.hero_index + 1) % len;
                }
            }
            Message::PlayHero => {
                let picks = self.home_showcase_albums();
                if let Some(hero) = picks.get(self.hero_index % picks.len().max(1)) {
                    let tracks = self
                        .db
                        .list_tracks_by_album(&hero.album, &hero.artist)
                        .unwrap_or_default();
                    self.play_collection(tracks, 0);
                }
            }
            Message::EnqueueHero => {
                let picks = self.home_showcase_albums();
                if let Some(hero) = picks.get(self.hero_index % picks.len().max(1)) {
                    let tracks = self
                        .db
                        .list_tracks_by_album(&hero.album, &hero.artist)
                        .unwrap_or_default();
                    let name = hero.album.clone();
                    self.queue.extend(tracks);
                    self.sync_upcoming();
                    self.toast = format!("Añadido a cola: {name}");
                }
            }
            Message::SelectArtist(name) => {
                self.artist_tracks = self.db.list_tracks_by_artist(&name).unwrap_or_default();
                self.selected_artist = Some(name);
            }
            Message::PlayArtistAll => {
                let items = self.artist_tracks.clone();
                self.play_collection(items, 0);
            }
            Message::PlayTrackFromList(idx) => {
                let list = self.tracks.clone();
                self.play_collection(list, idx);
            }
            Message::PlayTrack(t) => self.play_collection(vec![t], 0),
            Message::EnqueueTrack(t) => {
                let label = t.title.clone();
                self.queue.push(t);
                self.sync_upcoming();
                self.schedule_settings_save();
                self.set_toast(format!("Añadida a la cola: {label}"));
            }
            Message::PlayNextTrack(t) => {
                let label = t.title.clone();
                self.queue.play_next(t);
                self.sync_upcoming();
                self.schedule_settings_save();
                self.set_toast(format!("Sonará siguiente: {label}"));
            }
            Message::JumpQueue(idx) => {
                if self.queue.jump_to(idx).is_ok() {
                    self.play_current_from_queue();
                }
            }
            Message::RemoveQueue(idx) => {
                if self.queue.remove_at_order_pos(idx).is_ok() {
                    self.sync_upcoming();
                    self.schedule_settings_save();
                }
            }
            Message::MoveQueueUp(idx) => {
                if idx > 0 && self.queue.move_order(idx, idx - 1).is_ok() {
                    self.sync_upcoming();
                    self.schedule_settings_save();
                }
            }
            Message::MoveQueueDown(idx) => {
                if idx + 1 < self.queue.len() && self.queue.move_order(idx, idx + 1).is_ok() {
                    self.sync_upcoming();
                    self.schedule_settings_save();
                }
            }
            Message::ClearQueue => {
                self.queue.clear();
                self.playing_remote = false;
                self.current_streaming_item = None;
                self.lyrics_req_id += 1;
                self.lyrics_candidates_req_id += 1;
                self.rich_info_req_id += 1;
                self.lyrics_loading = false;
                self.lyrics_candidates_loading = false;
                self.rich_info_loading = false;
                self.confirm_reset_lyrics = false;
                let _ = self.engine.send(EngineCommand::Stop);
                self.current_mood = None;
                self.now_playing = None;
                self.lyrics_data = None;
                self.lyrics_track_sig.clear();
                self.lyrics_editing = false;
                self.lyrics_search_open = false;
                self.rich_info = None;
                self.rich_info_sig.clear();
                self.preferred_backdrop_key = None;
                self.fallback_backdrop_key = None;
                self.pending_restore_seek_ms = None;
                self.schedule_settings_save();
            }
            Message::UndoQueue => {
                if self.queue.undo() {
                    self.sync_upcoming();
                    self.schedule_settings_save();
                }
            }
            Message::RedoQueue => {
                if self.queue.redo() {
                    self.sync_upcoming();
                    self.schedule_settings_save();
                }
            }
            Message::SelectRadioCategory(cat) => {
                self.radio_category = cat;
                self.radio_query.clear();
                self.load_radio();
            }
            Message::ReloadRadio => self.load_radio(),
            Message::PlayRadio(st) => self.play_radio_station(st),
            Message::SelectStreamingSource(src) => {
                self.extra_stream_mode = 0;
                self.streaming_source = src;
                self.load_streaming();
            }
            Message::SelectMusicMp3Category(cat) => {
                self.musicmp3_cat = if self.musicmp3_cat == cat { None } else { cat };
                self.streaming_query.clear();
                self.stream_select_mode = false;
                self.selected_stream_ids.clear();
                self.load_streaming();
            }
            Message::SelectAudiusGenre(g) => {
                self.audius_genre = g;
                self.streaming_query.clear();
                self.load_streaming();
            }
            Message::SelectArchiveCategory(c) => {
                self.archive_cat = c;
                self.streaming_query.clear();
                self.load_streaming();
            }
            Message::ReloadStreaming => {
                if self.extra_stream_mode == 1 {
                    self.load_catalog_explore();
                } else if self.extra_stream_mode == 2 || self.extra_stream_mode == 3 {
                    self.load_extra_streaming(self.extra_stream_mode);
                } else {
                    self.load_streaming();
                }
            }
            Message::OpenStreamingItem(item) => match item.kind {
                StreamingKind::Track => {
                    self.stream_queue = vec![StreamQueueEntry::Direct(item.clone())];
                    self.stream_queue_idx = 0;
                    self.play_streaming_track(item);
                }
                StreamingKind::Album => self.load_remote_album(item),
            },
            Message::CloseRemoteAlbum => self.selected_remote_album = None,
            Message::PlayRemoteTrackInList { tracks, index } => {
                if tracks.is_empty() {
                    return Task::none();
                }
                let idx = index.min(tracks.len() - 1);
                self.stream_queue = tracks.into_iter().map(StreamQueueEntry::Direct).collect();
                self.play_stream_queue_entry(idx);
            }
            Message::TogglePlayPause => match self.snap.state {
                PlaybackState::Playing => {
                    let _ = self.engine.send(EngineCommand::Pause);
                }
                PlaybackState::Paused => {
                    let _ = self.engine.send(EngineCommand::Resume);
                }
                PlaybackState::Stopped => {
                    let resume_ms = self.pending_restore_seek_ms.take();
                    if self.playing_remote {
                        if let Some(item) = self.current_streaming_item.clone() {
                            self.play_streaming_track(item);
                            if let Some(ms) = resume_ms && ms > 0 {
                                let _ = self.engine.send(EngineCommand::SeekMs(ms));
                            }
                        }
                    } else if self.queue.current().is_some() {
                        self.play_current_from_queue();
                        if let Some(ms) = resume_ms && ms > 0 {
                            let _ = self.engine.send(EngineCommand::SeekMs(ms));
                            self.snap.position_ms = ms;
                        }
                    } else if !self.tracks.is_empty() {
                        self.play_collection(self.tracks.clone(), 0);
                    }
                }
            },
            Message::NextTrack => {
                if self.playing_remote {
                    self.advance_stream_queue(false);
                } else if self.queue.advance().is_some() {
                    self.play_current_from_queue();
                } else {
                    let _ = self.engine.send(EngineCommand::Stop);
                }
            }
            Message::PrevTrack => {
                if self.snap.is_live {
                    return Task::none();
                }
                if self.playing_remote {
                    self.prev_stream_queue();
                } else if self.snap.position_ms > 3_000 {
                    let _ = self.engine.send(EngineCommand::SeekMs(0));
                    self.snap.position_ms = 0;
                    self.lyrics_manual_hold_ticks = 0;
                    self.last_active_lyric_idx = None;
                } else if self.queue.previous().is_some() {
                    self.play_current_from_queue();
                }
            }
            Message::SeekRatio(ratio) => {
                if !self.snap.is_live
                    && let Some(dur) = self.snap.duration_ms
                {
                    let target = ((dur as f32) * ratio.clamp(0.0, 1.0)) as u64;
                    let _ = self.engine.send(EngineCommand::SeekMs(target));
                    self.snap.position_ms = target;
                    if let Some(ref m) = self.mpris {
                        m.emit_seeked(target);
                    }
                    self.lyrics_manual_hold_ticks = 0;
                    self.last_active_lyric_idx = None;
                    return self.maybe_autoscroll_lyrics();
                }
            }
            Message::VolumeChanged(v) => {
                self.volume = v.clamp(0.0, 1.5);
                self.muted = self.volume <= 0.001;
                if !self.muted {
                    self.pre_mute_volume = self.volume;
                }
                let _ = self.engine.send(EngineCommand::SetVolume(self.volume));
                self.schedule_settings_save();
            }
            Message::ToggleMute => {
                if self.muted {
                    self.muted = false;
                    self.volume = self.pre_mute_volume.max(0.15);
                } else {
                    self.pre_mute_volume = self.volume;
                    self.muted = true;
                    self.volume = 0.0;
                }
                let _ = self.engine.send(EngineCommand::SetVolume(self.volume));
                self.schedule_settings_save();
            }
            Message::ToggleShuffle => {
                let next = !self.queue.is_shuffle();
                self.queue.set_shuffle(next);
                self.sync_upcoming();
                self.schedule_settings_save();
            }
            Message::CycleRepeat => {
                let next = match self.queue.repeat_mode() {
                    RepeatMode::Off => RepeatMode::All,
                    RepeatMode::All => RepeatMode::One,
                    RepeatMode::One => RepeatMode::Off,
                };
                self.queue.set_repeat_mode(next);
                self.sync_upcoming();
                self.schedule_settings_save();
            }
            Message::ToggleReplayGain => {
                self.rg_enabled = !self.rg_enabled;
                let _ = self
                    .engine
                    .send(EngineCommand::SetReplayGainEnabled(self.rg_enabled));
                if !self.playing_remote
                    && let Some(t) = self.queue.current()
                    && let Some(ref mut np) = self.now_playing
                {
                    np.badge = match (self.rg_enabled, t.rg_track_gain_db) {
                        (true, Some(g)) => format!("{} · RG {g:+.1} dB", t.format.to_uppercase()),
                        _ => t.format.to_uppercase(),
                    };
                }
                self.schedule_settings_save();
            }
            Message::PreampChanged(db) => {
                self.preamp_db = db.clamp(-12.0, 12.0);
                let _ = self.engine.send(EngineCommand::SetPreampDb(self.preamp_db));
                self.schedule_settings_save();
            }
            Message::EqBandChanged(idx, db) => {
                self.eq_gains[idx] = db.clamp(-12.0, 12.0);
                self.eq_preset_name = "Personalizado";
                let _ = self.engine.send(EngineCommand::SetEqGains(self.eq_gains));
                self.schedule_settings_save();
            }
            Message::ApplyEqPreset(idx) => {
                if let Some(p) = EQ_PRESETS.get(idx) {
                    self.eq_gains = p.gains;
                    self.eq_preset_name = p.name;
                    let _ = self.engine.send(EngineCommand::SetEqGains(self.eq_gains));
                    self.schedule_settings_save();
                }
            }
            Message::ScanPathChanged(p) => {
                self.scan_path_input = p;
            }
            Message::AddMusicDir => {
                let raw = self.scan_path_input.trim().to_string();
                let path = PathBuf::from(&raw);
                if raw.is_empty() || !path.is_dir() {
                    self.set_toast("Escribe la ruta de una carpeta existente");
                } else if self
                    .ui_settings
                    .music_dirs
                    .iter()
                    .any(|d| Path::new(d) == path.as_path())
                {
                    self.set_toast("Esa carpeta ya está en la biblioteca");
                } else {
                    self.ui_settings.music_dirs.push(raw);
                    self.ui_settings.music_dir =
                        self.ui_settings.music_dirs.first().cloned().unwrap_or_default();
                    self.scan_path_input.clear();
                    self.flush_settings_and_session();
                    self.start_scan();
                }
            }
            Message::RemoveMusicDir(idx) => {
                if idx < self.ui_settings.music_dirs.len() {
                    let removed = self.ui_settings.music_dirs.remove(idx);
                    self.ui_settings.music_dir =
                        self.ui_settings.music_dirs.first().cloned().unwrap_or_default();
                    let _ = self.db.delete_tracks_under_root(Path::new(&removed));
                    self.duplicates = None;
                    self.reload_library_views(true);
                    self.refresh_suggested_playlists();
                    self.flush_settings_and_session();
                    self.set_toast(format!("Carpeta quitada (archivos intactos): {removed}"));
                }
            }
            Message::StartScan => self.start_scan(),
            Message::StartReplayGain => self.start_replaygain_batch(),
            Message::CancelReplayGain => {
                if let Some(flag) = &self.rg_cancel {
                    flag.store(true, Ordering::Relaxed);
                }
            }
            Message::RefreshDuplicates => {
                self.duplicates = None;
                self.start_duplicates_scan();
            }
            Message::ReactCurrent(mode) => {
                let Some(meta) = self.now_playing.clone() else {
                    return Task::none();
                };
                let src = if meta.is_live {
                    "radio"
                } else if meta.is_remote {
                    self.current_streaming_item
                        .as_ref()
                        .map(|s| s.source.as_str())
                        .unwrap_or("streaming")
                } else {
                    "local"
                };
                let uid = make_track_uid(&meta.artist, &meta.title, src, &meta.title);
                let prev = self.reactions_map.get(&uid).cloned();
                let (vote, is_fav, ev_type) = match mode {
                    "fav" => {
                        let next_fav = !prev.as_ref().is_some_and(|r| r.is_favorite);
                        (if next_fav { 1 } else { 0 }, next_fav, if next_fav { "favorite" } else { "neutral" })
                    }
                    "like" => {
                        let next_like = prev.as_ref().map(|r| r.vote).unwrap_or(0) != 1 || prev.as_ref().is_some_and(|r| r.is_favorite);
                        (if next_like { 1 } else { 0 }, false, if next_like { "like" } else { "neutral" })
                    }
                    _ => {
                        let next_dis = prev.as_ref().map(|r| r.vote).unwrap_or(0) != -1;
                        (if next_dis { -1 } else { 0 }, false, if next_dis { "dislike" } else { "neutral" })
                    }
                };
                let now_ts = current_unix_secs();
                let rx = TrackReaction {
                    track_uid: uid.clone(),
                    artist: meta.artist.clone(),
                    title: meta.title.clone(),
                    album: meta.album.clone(),
                    genre: None,
                    year: None,
                    source: src.into(),
                    stream_url: self.current_streaming_item.as_ref().and_then(|s| s.stream_url.clone()),
                    artwork_url: meta.art_url.clone(),
                    duration_ms: self.snap.duration_ms.unwrap_or(0),
                    vote,
                    is_favorite: is_fav,
                    updated_at: now_ts,
                };
                if vote == 0 && !is_fav {
                    let _ = self.db.delete_reaction(&uid);
                    self.set_toast(format!("Reacción quitada: {}", meta.title));
                } else {
                    let _ = self.db.set_reaction(&rx);
                    let _ = self.db.record_playback_event(&PlaybackEvent {
                        track_uid: uid.clone(),
                        artist: meta.artist.clone(),
                        genre: None,
                        year: None,
                        event_type: ev_type.into(),
                        hour_bucket: hour_bucket_from_unix(now_ts, -5),
                        weight: event_weight(ev_type),
                        ts: now_ts,
                    });
                    if is_fav {
                        self.set_toast(format!("Añadida a Favoritas: {}", meta.title));
                    } else if vote > 0 {
                        self.set_toast(format!("Me gusta: {}", meta.title));
                    } else {
                        self.set_toast(format!("En «No me gusta» (disponible para fiesta): {}", meta.title));
                    }
                }
                self.reload_taste_state();
                self.refresh_suggested_playlists();
                if vote < 0 && self.ui_settings.skip_on_dislike && !self.ui_settings.party_mode_mix && !self.playing_remote {
                    return self.update(Message::NextTrack);
                }
            }
            Message::ClearReaction(uid) => {
                let _ = self.db.delete_reaction(&uid);
                self.confirm_delete_disliked_uid = None;
                self.reload_taste_state();
                self.refresh_suggested_playlists();
                self.set_toast("Canción quitada de la lista");
            }
            Message::PlayReactionTrack(r) => {
                self.request_resolve_and_play(
                    r.artist,
                    r.title,
                    (r.duration_ms > 0).then_some(r.duration_ms),
                    r.artwork_url,
                    (!r.album.trim().is_empty()).then_some(r.album),
                );
            }
            Message::RequestDeleteDisliked(uid) => self.confirm_delete_disliked_uid = Some(uid),
            Message::CancelDeleteDisliked => self.confirm_delete_disliked_uid = None,
            Message::ConfirmDeleteDisliked(uid) => {
                self.confirm_delete_disliked_uid = None;
                if let Some(track) = self
                    .tracks
                    .iter()
                    .find(|t| make_track_uid(&t.artist, &t.title, "local", &t.path) == uid)
                    .cloned()
                {
                    let p = Path::new(&track.path);
                    let allowed = self
                        .ui_settings
                        .music_dirs
                        .iter()
                        .any(|d| p.starts_with(Path::new(d)));
                    if allowed {
                        let _ = std::fs::remove_file(p);
                        let _ = self.db.delete_track_by_id(track.id);
                        let _ = self.db.delete_reaction(&uid);
                        self.reload_library_views(false);
                        self.reload_taste_state();
                        self.refresh_suggested_playlists();
                        self.set_toast(format!("Eliminada del dispositivo: {}", track.title));
                    } else {
                        self.set_toast("Solo se borran archivos dentro de tus carpetas locales configuradas");
                    }
                } else {
                    let _ = self.db.delete_reaction(&uid);
                    self.reload_taste_state();
                    self.set_toast("Quitada de «No me gusta» (no había archivo local)");
                }
            }
            Message::ToggleSkipOnDislike => {
                self.ui_settings.skip_on_dislike = !self.ui_settings.skip_on_dislike;
                self.ui_settings.save_to_db(&mut self.db);
            }
            Message::TogglePartyModeMix => {
                self.ui_settings.party_mode_mix = !self.ui_settings.party_mode_mix;
                self.ui_settings.save_to_db(&mut self.db);
                self.refresh_suggested_playlists();
                self.set_toast(if self.ui_settings.party_mode_mix {
                    "Modo fiesta activo en mixes sugeridos"
                } else {
                    "Modo fiesta desactivado (se saltan «No me gusta»)"
                });
            }
            Message::ToggleSelectedPlaylistPartyMode => {
                if let Some(pid) = self.selected_playlist_id
                    && let Some(pl) = self.playlists.iter().find(|p| p.id == pid)
                {
                    let next = !pl.party_mode;
                    if self.db.set_playlist_party_mode(pid, next).is_ok() {
                        self.reload_playlists(false);
                        self.set_toast(if next {
                            "Modo fiesta activado en esta playlist"
                        } else {
                            "Modo fiesta desactivado"
                        });
                    }
                }
            }
            Message::ExportTasteProfile => {
                if let Ok(exp) = self.db.export_taste()
                    && let Ok(raw) = serde_json::to_string_pretty(&exp)
                {
                    let base = PathBuf::from(&self.ui_settings.downloads_dir);
                    let dest = base.join("ainsuca-taste.json");
                    if std::fs::write(&dest, raw).is_ok() {
                        self.set_toast(format!("Perfil exportado en {}", dest.display()));
                    } else {
                        self.set_toast("No se pudo guardar ainsuca-taste.json");
                    }
                }
            }
            Message::RefreshTaste => {
                self.reload_taste_state();
                self.refresh_suggested_playlists();
                self.set_toast("Perfil y mixes actualizados");
            }
            Message::TogglePlugin { id, enabled } => {
                let _ = set_plugin_enabled(&id, enabled);
                self.plugins_list = list_plugins();
                if id == "yt-dlp" && !enabled && self.extra_stream_mode == 3 {
                    self.extra_stream_mode = 0;
                }
                self.set_toast(format!(
                    "Plugin «{id}»: {}",
                    if enabled { "activado" } else { "desactivado" }
                ));
            }
            Message::OpenCatalogExplore => {
                self.extra_stream_mode = 1;
                self.page = Page::Streaming;
                self.load_catalog_explore();
            }
            Message::OpenSoundCloudMode => {
                self.extra_stream_mode = 2;
                self.page = Page::Streaming;
                self.load_extra_streaming(2);
            }
            Message::OpenYtMusicMode => {
                self.extra_stream_mode = 3;
                self.page = Page::Streaming;
                self.load_extra_streaming(3);
            }
            Message::OpenCatalogArtist(id) => {
                self.catalog_req_id += 1;
                let req_id = self.catalog_req_id;
                self.catalog_loading = true;
                self.catalog_album_detail = None;
                self.catalog_playlist_detail = None;
                let tx = self.bg_tx.clone();
                thread::spawn(move || {
                    let res = fetch_deezer_artist_detail(id).map_err(|e| e.to_string());
                    let _ = tx.send(BgEvent::CatalogArtistLoaded { req_id, result: res });
                });
            }
            Message::OpenCatalogAlbum(id) => {
                self.catalog_req_id += 1;
                let req_id = self.catalog_req_id;
                self.catalog_loading = true;
                self.catalog_artist_detail = None;
                self.catalog_playlist_detail = None;
                let tx = self.bg_tx.clone();
                thread::spawn(move || {
                    let res = fetch_deezer_album_tracks(id).map_err(|e| e.to_string());
                    let _ = tx.send(BgEvent::CatalogAlbumLoaded { req_id, result: res });
                });
            }
            Message::OpenCatalogPlaylist(id) => {
                self.catalog_req_id += 1;
                let req_id = self.catalog_req_id;
                self.catalog_loading = true;
                self.catalog_artist_detail = None;
                self.catalog_album_detail = None;
                let tx = self.bg_tx.clone();
                thread::spawn(move || {
                    let res = fetch_deezer_playlist(id).map_err(|e| e.to_string());
                    let _ = tx.send(BgEvent::CatalogPlaylistLoaded { req_id, result: res });
                });
            }
            Message::CloseCatalogDetail => {
                self.catalog_artist_detail = None;
                self.catalog_album_detail = None;
                self.catalog_playlist_detail = None;
            }
            Message::PlayCatalogTrackInList { tracks, index } => {
                if tracks.is_empty() {
                    return Task::none();
                }
                let idx = index.min(tracks.len() - 1);
                self.stream_queue = tracks.into_iter().map(StreamQueueEntry::Catalog).collect();
                self.play_stream_queue_entry(idx);
            }
            Message::CopyDebugReport => {
                let report = self.build_debug_report();
                self.set_toast("Informe técnico copiado al portapapeles");
                return iced::clipboard::write(report);
            }
            Message::OpenLogFile => {
                let p = logger::log_file_path();
                let target = p.parent().unwrap_or(&p).to_path_buf();
                let _ = std::fs::create_dir_all(&target);
                open_with_system(&p.to_string_lossy());
                self.set_toast(format!("Abriendo {}", p.display()));
            }
            Message::ReportIssue => {
                let report = self.build_debug_report();
                let summary = self
                    .snap
                    .last_error
                    .as_deref()
                    .unwrap_or("Error o comportamiento inesperado");
                let url = logger::build_github_issue_url(summary, &report);
                open_with_system(&url);
                self.set_toast("Abriendo reporte prellenado en GitHub Issues…");
            }
            Message::ClearDebugLogs => {
                self.devtools.events.clear();
                logger::clear_log_file();
                self.set_toast("Logs de diagnóstico limpiados");
            }
            Message::OpenCatalogTrackDownloadModal(t) => {
                self.download_modal_items.clear();
                self.pending_catalog_download = Some(PendingCatalogDownload::Track(t));
            }
            Message::OpenCatalogAlbumDownloadModal(al) => {
                self.download_modal_items.clear();
                self.pending_catalog_download = Some(PendingCatalogDownload::Album(al));
            }
            Message::OpenCatalogTracksDownloadModal { label, tracks } => {
                if !tracks.is_empty() {
                    self.download_modal_items.clear();
                    self.pending_catalog_download = Some(PendingCatalogDownload::Tracks { label, tracks });
                }
            }
            Message::CheckForUpdates => {
                if !self.update_checking {
                    self.update_checking = true;
                    self.update_status_msg = "Consultando GitHub Releases…".into();
                    let tx = self.bg_tx.clone();
                    thread::spawn(move || {
                        let result = check_latest_release(DEFAULT_GITHUB_REPO, CURRENT_VERSION)
                            .map_err(|e| e.to_string());
                        let _ = tx.send(BgEvent::UpdateCheckFinished { result });
                    });
                }
            }
            Message::InstallUpdate => {
                if !self.update_installing
                    && let Some(info) = self.update_info.clone()
                    && info.update_available
                {
                    self.update_installing = true;
                    self.update_status_msg = format!("Descargando y verificando {}…", info.tag);
                    let version = info.latest_version.clone();
                    let tx = self.bg_tx.clone();
                    thread::spawn(move || {
                        #[cfg(windows)]
                        let result: Result<PathBuf, String> = {
                            if let Some(ref url) = info
                                .windows_asset_url
                                .clone()
                                .or(info.windows_win7_asset_url.clone())
                            {
                                open_with_system(url);
                                Ok(PathBuf::from(url))
                            } else {
                                open_with_system(&info.release_url);
                                Ok(PathBuf::from(&info.release_url))
                            }
                        };
                        #[cfg(not(windows))]
                        let result = {
                            let install_dir = std::env::var("HOME")
                                .map(|h| PathBuf::from(h).join(".local/bin"))
                                .unwrap_or_else(|_| PathBuf::from("."));
                            apply_linux_update(&info, &install_dir)
                                .map_err(|e| e.to_string())
                        };
                        let _ = tx.send(BgEvent::UpdateInstallFinished { version, result });
                    });
                }
            }
            Message::DismissSplash => {
                self.splash_ticks = 0;
            }
            Message::ScreenshotCaptured(ss) => {
                let pending = std::mem::take(&mut self.devtools.pending_screenshots);
                for (path_str, reply) in pending {
                    let res = devtools::save_screenshot_png(Path::new(&path_str), &ss);
                    match &res {
                        Ok(_) => self.devtools.record("info", format!("screenshot: {path_str}")),
                        Err(e) => self.devtools.record("error", format!("screenshot failed: {e}")),
                    }
                    let _ = reply.send(res);
                }
            }
            Message::KeyPressed(key, mods) => {
                if matches!(key, keyboard::Key::Named(keyboard::key::Named::Escape)) {
                    if !self.download_modal_items.is_empty()
                        || self.pending_catalog_download.take().is_some()
                        || self.playlist_picker_track.take().is_some()
                    {
                        self.download_modal_items.clear();
                        return Task::none();
                    }
                    if self.confirm_delete_playlist.take().is_some() {
                        return Task::none();
                    }
                    if self.confirm_reset_lyrics {
                        self.confirm_reset_lyrics = false;
                        return Task::none();
                    }
                    if self.lyrics_search_open {
                        self.lyrics_search_open = false;
                        return Task::none();
                    }
                    if self.lyrics_editing {
                        self.lyrics_editing = false;
                        self.last_active_lyric_idx = None;
                        return self.maybe_autoscroll_lyrics();
                    }
                    if self.show_info_drawer {
                        self.show_info_drawer = false;
                        return Task::none();
                    }
                    if self.show_discovery {
                        self.show_discovery = false;
                        return Task::none();
                    }
                    if self.selected_remote_album.take().is_some()
                        || self.selected_album.take().is_some()
                    {
                        return Task::none();
                    }
                }
                if mods.command() {
                    match key {
                        keyboard::Key::Character(ref c) if c.eq_ignore_ascii_case("f") => {
                            return iced::widget::operation::focus(self.search_id.clone());
                        }
                        keyboard::Key::Named(keyboard::key::Named::ArrowRight)
                            if !self.lyrics_editing =>
                        {
                            return self.update(Message::NextTrack);
                        }
                        keyboard::Key::Named(keyboard::key::Named::ArrowLeft)
                            if !self.lyrics_editing =>
                        {
                            return self.update(Message::PrevTrack);
                        }
                        _ => {}
                    }
                }
            }
        }
        Task::none()
    }

    fn subscription(&self) -> Subscription<Message> {
        let active = self.snap.state == PlaybackState::Playing
            || self.scanning
            || self.rg_running
            || self.active_download_count() > 0
            || self.radio_loading
            || self.streaming_loading
            || self.catalog_loading
            || self.remote_album_loading
            || self.lyrics_loading
            || self.lyrics_candidates_loading
            || self.rich_info_loading
            || self.discovery_loading
            || self.toast_ticks > 0
            || self.splash_ticks > 0
            || self.settings_dirty_ticks > 0
            || self.search_dirty_ticks > 0
            || self.ignore_scroll_ticks > 0;
        let interval = if active { 66 } else { 120 };
        let ticks = time::every(Duration::from_millis(interval)).map(|_| Message::Tick);
        let keys = keyboard::listen().filter_map(|event| match event {
            keyboard::Event::KeyPressed { key, modifiers, .. } => {
                Some(Message::KeyPressed(key, modifiers))
            }
            _ => None,
        });
        let resizes = window::resize_events().map(|(_id, sz)| Message::WindowResized(sz));
        Subscription::batch([ticks, keys, resizes])
    }

    fn current_art_url(&self) -> Option<String> {
        let meta = self.now_playing.as_ref()?;
        if let Some(ref k) = meta.cover_key
            && let Some(file_url) = self.covers.cached_art_url(k)
        {
            return Some(file_url);
        }
        if let Some(ref u) = meta.art_url
            && is_http_url(u)
        {
            return Some(u.clone());
        }
        if let Some(ref info) = self.rich_info {
            if let Some(ref u) = info.album_cover_url
                && is_http_url(u)
            {
                return Some(u.clone());
            }
            if let Some(ref u) = info.artist_image_url
                && is_http_url(u)
            {
                return Some(u.clone());
            }
        }
        None
    }

    fn sync_mpris(&mut self) {
        let art_url = self.current_art_url();
        let playback_status = match self.snap.state {
            PlaybackState::Playing => "Playing",
            PlaybackState::Paused => "Paused",
            PlaybackState::Stopped => "Stopped",
        };
        let loop_status = match self.queue.repeat_mode() {
            RepeatMode::Off => "None",
            RepeatMode::All => "Playlist",
            RepeatMode::One => "Track",
        };
        let (track_id, title, artist, album, can_seek, can_go_next, can_go_previous) =
            if let Some(ref meta) = self.now_playing {
                (
                    format!("/org/mpris/MediaPlayer2/Track/{}", self.mpris_track_seq.max(1)),
                    meta.title.clone(),
                    meta.artist.clone(),
                    meta.album.clone(),
                    !meta.is_live,
                    !self.playing_remote && !self.queue.is_empty(),
                    !meta.is_live && (!self.playing_remote || self.snap.position_ms > 0),
                )
            } else {
                (
                    "/org/mpris/MediaPlayer2/TrackList/NoTrack".into(),
                    String::new(),
                    String::new(),
                    String::new(),
                    false,
                    !self.queue.is_empty(),
                    !self.queue.is_empty(),
                )
            };
        let dur_us = if self.now_playing.as_ref().is_some_and(|m| m.is_live) {
            None
        } else {
            self.snap.duration_ms.map(|d| (d as i64).saturating_mul(1000))
        };
        let snap = MprisSnapshot {
            playback_status,
            loop_status,
            shuffle: self.queue.is_shuffle(),
            volume: self.volume as f64,
            position_us: (self.snap.position_ms as i64).saturating_mul(1000),
            duration_us: dur_us,
            track_id,
            title,
            artist,
            album,
            art_url,
            can_go_next,
            can_go_previous,
            can_play: true,
            can_pause: true,
            can_seek,
        };
        if let Some(ref mut mpris) = self.mpris {
            mpris.update(snap);
        }
    }

    fn status_json(&self) -> serde_json::Value {
        let state = match self.snap.state {
            PlaybackState::Playing => "playing",
            PlaybackState::Paused => "paused",
            PlaybackState::Stopped => "stopped",
        };
        let repeat = match self.queue.repeat_mode() {
            RepeatMode::Off => "off",
            RepeatMode::All => "all",
            RepeatMode::One => "one",
        };
        let page = format!("{:?}", self.page);
        let stage_mode = format!("{:?}", self.stage_mode);
        let art_url = self.current_art_url();
        let np = self.now_playing.as_ref().map(|m| {
            serde_json::json!({
                "title": m.title,
                "artist": m.artist,
                "album": m.album,
                "subtitle": m.subtitle,
                "badge": m.badge,
                "art_url": art_url,
                "is_live": m.is_live,
                "is_remote": m.is_remote,
            })
        });
        serde_json::json!({
            "state": state,
            "now_playing": np,
            "position_ms": self.snap.position_ms,
            "duration_ms": self.snap.duration_ms,
            "is_live": self.snap.is_live,
            "playing_remote": self.playing_remote,
            "volume": self.volume,
            "muted": self.muted,
            "shuffle": self.queue.is_shuffle(),
            "repeat": repeat,
            "replaygain": self.rg_enabled,
            "preamp_db": self.preamp_db,
            "eq_preset": self.eq_preset_name,
            "eq_gains": self.eq_gains,
            "queue_len": self.queue.len(),
            "page": page,
            "stage_mode": stage_mode,
            "active_downloads": self.active_download_count(),
            "downloads": self.downloads.iter().map(|d| serde_json::json!({
                "id": d.id,
                "title": d.item.title,
                "artist": d.item.artist,
                "source": d.item.source,
                "status": d.status_key(),
                "bytes_done": d.bytes_done,
                "bytes_total": d.bytes_total,
                "indexed": d.indexed,
                "dest_path": d.dest_path.as_ref().map(|p| p.to_string_lossy().into_owned()),
            })).collect::<Vec<_>>(),
            "scanning": self.scanning,
            "rg_running": self.rg_running,
            "last_error": self.snap.last_error,
            "toast": self.toast,
        })
    }

    fn drain_external_cmds(&mut self) -> Task<Message> {
        let mut cmds = Vec::new();
        while let Ok(c) = self.ext_rx.try_recv() {
            cmds.push(c);
        }
        let mut tasks = Vec::new();
        for c in cmds {
            match c {
                ExternalCmd::Play => {
                    if self.snap.state != PlaybackState::Playing {
                        tasks.push(self.update(Message::TogglePlayPause));
                    }
                }
                ExternalCmd::Pause => {
                    if self.snap.state == PlaybackState::Playing {
                        let _ = self.engine.send(EngineCommand::Pause);
                    }
                }
                ExternalCmd::PlayPause => {
                    tasks.push(self.update(Message::TogglePlayPause));
                }
                ExternalCmd::Stop => {
                    let _ = self.engine.send(EngineCommand::Stop);
                }
                ExternalCmd::Next => {
                    tasks.push(self.update(Message::NextTrack));
                }
                ExternalCmd::Prev => {
                    tasks.push(self.update(Message::PrevTrack));
                }
                ExternalCmd::SeekRelativeUs(offset_us) => {
                    if !self.snap.is_live {
                        let cur = self.snap.position_ms as i64;
                        let target = (cur + offset_us / 1000).max(0) as u64;
                        let clamped = match self.snap.duration_ms {
                            Some(d) => target.min(d),
                            None => target,
                        };
                        tasks.push(self.update(Message::SeekMs(clamped)));
                    }
                }
                ExternalCmd::SetPositionMs(ms) => {
                    tasks.push(self.update(Message::SeekMs(ms)));
                }
                ExternalCmd::SetVolume(v) => {
                    tasks.push(self.update(Message::VolumeChanged(v)));
                }
                ExternalCmd::SetShuffle(enable) => {
                    if self.queue.is_shuffle() != enable {
                        tasks.push(self.update(Message::ToggleShuffle));
                    }
                }
                ExternalCmd::SetLoopStatus(status) => {
                    let mode = match status.as_str() {
                        "Track" | "one" => RepeatMode::One,
                        "Playlist" | "all" => RepeatMode::All,
                        _ => RepeatMode::Off,
                    };
                    self.queue.set_repeat_mode(mode);
                    self.sync_upcoming();
                    self.schedule_settings_save();
                }
                ExternalCmd::Raise => {
                    tasks.push(window::oldest().and_then(window::gain_focus));
                }
                ExternalCmd::Quit => {
                    self.flush_settings_and_session();
                    tasks.push(iced::exit());
                }
                ExternalCmd::OpenUri(uri) => {
                    if is_http_url(&uri) {
                        let item = StreamingItem {
                            id: uri.clone(),
                            title: uri.clone(),
                            artist: "Stream".into(),
                            meta: String::new(),
                            kind: StreamingKind::Track,
                            source: "URI".into(),
                            artwork_url: None,
                            stream_url: Some(uri),
                            duration_ms: None,
                            referer: None,
                            user_agent: None,
                        };
                        self.play_streaming_track(item);
                    } else if let Some(path_str) = uri.strip_prefix("file://") {
                        let p = path_str.replace("%20", " ");
                        if let Ok(all) = self.db.list_tracks(None)
                            && let Some(t) = all.into_iter().find(|x| x.path == p)
                        {
                            self.play_collection(vec![t], 0);
                        }
                    }
                }
                ExternalCmd::IpcRequest { cmd, args, reply } => {
                    if matches!(
                        cmd.as_str(),
                        "screenshot" | "ui_snapshot" | "ui_logs" | "resize" | "set_theme" | "ui_action"
                    ) {
                        if let Some(t) = self.handle_devtools_ipc(&cmd, &args, reply) {
                            tasks.push(t);
                        }
                    } else {
                        let (res, t) = self.handle_ipc_request(&cmd, &args);
                        let _ = reply.send(res);
                        tasks.push(t);
                    }
                }
            }
        }
        Task::batch(tasks)
    }

    fn resolve_track_arg(&self, args: &serde_json::Value) -> Result<Track, String> {
        if let Some(id) = args.get("track_id").and_then(serde_json::Value::as_i64) {
            return self
                .db
                .list_tracks(None)
                .map_err(|e| e.to_string())?
                .into_iter()
                .find(|t| t.id == id)
                .ok_or_else(|| format!("track_id {id} no encontrado"));
        }
        if let Some(path) = args.get("path").and_then(serde_json::Value::as_str) {
            return self
                .db
                .list_tracks(None)
                .map_err(|e| e.to_string())?
                .into_iter()
                .find(|t| t.path == path)
                .ok_or_else(|| format!("ruta no encontrada en biblioteca: {path}"));
        }
        if let Some(q) = args.get("query").and_then(serde_json::Value::as_str) {
            return self
                .db
                .search(q, 1)
                .map_err(|e| e.to_string())?
                .into_iter()
                .next()
                .ok_or_else(|| format!("sin coincidencias para '{q}'"));
        }
        Err("especifica 'track_id', 'path' o 'query'".into())
    }

    fn handle_ipc_request(
        &mut self,
        cmd: &str,
        args: &serde_json::Value,
    ) -> (Result<serde_json::Value, String>, Task<Message>) {
        match cmd {
            "status" => (Ok(self.status_json()), Task::none()),
            "play" => {
                let t = if self.snap.state != PlaybackState::Playing {
                    self.update(Message::TogglePlayPause)
                } else {
                    Task::none()
                };
                (Ok(self.status_json()), t)
            }
            "pause" => {
                let _ = self.engine.send(EngineCommand::Pause);
                (Ok(serde_json::json!({"paused": true})), Task::none())
            }
            "toggle" => {
                let t = self.update(Message::TogglePlayPause);
                (Ok(self.status_json()), t)
            }
            "stop" => {
                let _ = self.engine.send(EngineCommand::Stop);
                (Ok(serde_json::json!({"stopped": true})), Task::none())
            }
            "next" => {
                let t = self.update(Message::NextTrack);
                (Ok(self.status_json()), t)
            }
            "prev" => {
                let t = self.update(Message::PrevTrack);
                (Ok(self.status_json()), t)
            }
            "seek" => {
                if self.snap.is_live {
                    return (Err("no se puede buscar en emisión en vivo".into()), Task::none());
                }
                let target_ms = if let Some(pos) = args.get("pos_ms").and_then(serde_json::Value::as_u64) {
                    pos
                } else if let Some(delta) = args.get("delta_ms").and_then(serde_json::Value::as_i64) {
                    (self.snap.position_ms as i64 + delta).max(0) as u64
                } else {
                    return (Err("falta 'pos_ms' o 'delta_ms'".into()), Task::none());
                };
                let t = self.update(Message::SeekMs(target_ms));
                (Ok(serde_json::json!({"position_ms": target_ms})), t)
            }
            "volume" => {
                let Some(val) = args.get("value").and_then(serde_json::Value::as_f64) else {
                    return (Err("falta 'value'".into()), Task::none());
                };
                let t = self.update(Message::VolumeChanged(val as f32));
                (Ok(serde_json::json!({"volume": self.volume})), t)
            }
            "mute" => {
                let target = args.get("state").and_then(serde_json::Value::as_bool);
                let t = match target {
                    Some(m) if m != self.muted => self.update(Message::ToggleMute),
                    None => self.update(Message::ToggleMute),
                    _ => Task::none(),
                };
                (Ok(serde_json::json!({"muted": self.muted, "volume": self.volume})), t)
            }
            "shuffle" => {
                let target = args.get("state").and_then(serde_json::Value::as_bool);
                let t = match target {
                    Some(s) if s != self.queue.is_shuffle() => self.update(Message::ToggleShuffle),
                    None => self.update(Message::ToggleShuffle),
                    _ => Task::none(),
                };
                (Ok(serde_json::json!({"shuffle": self.queue.is_shuffle()})), t)
            }
            "repeat" => {
                let mode = match args.get("mode").and_then(serde_json::Value::as_str).unwrap_or("") {
                    "off" | "None" => RepeatMode::Off,
                    "all" | "Playlist" => RepeatMode::All,
                    "one" | "Track" => RepeatMode::One,
                    other => return (Err(format!("modo repeat inválido: '{other}' (usa off|all|one)")), Task::none()),
                };
                self.queue.set_repeat_mode(mode);
                self.sync_upcoming();
                self.schedule_settings_save();
                (Ok(serde_json::json!({"repeat": format!("{mode:?}").to_lowercase()})), Task::none())
            }
            "preamp" => {
                let Some(db) = args.get("db").and_then(serde_json::Value::as_f64) else {
                    return (Err("falta 'db'".into()), Task::none());
                };
                if !db.is_finite() {
                    return (Err("valor dB no finito".into()), Task::none());
                }
                let t = self.update(Message::PreampChanged(db as f32));
                (Ok(serde_json::json!({"preamp_db": self.preamp_db})), t)
            }
            "replaygain" => {
                let target = args.get("enabled").and_then(serde_json::Value::as_bool);
                let t = match target {
                    Some(e) if e != self.rg_enabled => self.update(Message::ToggleReplayGain),
                    None => self.update(Message::ToggleReplayGain),
                    _ => Task::none(),
                };
                (Ok(serde_json::json!({"replaygain": self.rg_enabled})), t)
            }
            "eq" => {
                if let Some(preset) = args.get("preset").and_then(serde_json::Value::as_str) {
                    if let Some((idx, _)) = EQ_PRESETS
                        .iter()
                        .enumerate()
                        .find(|(_, p)| p.name.eq_ignore_ascii_case(preset))
                    {
                        let t = self.update(Message::ApplyEqPreset(idx));
                        return (Ok(serde_json::json!({"preset": self.eq_preset_name, "gains": self.eq_gains})), t);
                    }
                    return (Err(format!("preset EQ desconocido: '{preset}'")), Task::none());
                }
                if let Some(arr) = args.get("gains").and_then(serde_json::Value::as_array) {
                    if arr.len() != EQ_BAND_COUNT {
                        return (Err(format!("eq requiere {EQ_BAND_COUNT} bandas")), Task::none());
                    }
                    let mut gains = [0.0_f32; EQ_BAND_COUNT];
                    for (dst, v) in gains.iter_mut().zip(arr.iter()) {
                        let Some(f) = v.as_f64() else {
                            return (Err("banda EQ no numérica".into()), Task::none());
                        };
                        if !f.is_finite() || !(-12.0..=12.0).contains(&f) {
                            return (Err("banda EQ debe estar entre -12 y +12 dB".into()), Task::none());
                        }
                        *dst = f as f32;
                    }
                    self.eq_gains = gains;
                    self.eq_preset_name = "Personalizado";
                    let _ = self.engine.send(EngineCommand::SetEqGains(self.eq_gains));
                    self.schedule_settings_save();
                    return (Ok(serde_json::json!({"preset": self.eq_preset_name, "gains": self.eq_gains})), Task::none());
                }
                (Ok(serde_json::json!({"preset": self.eq_preset_name, "gains": self.eq_gains})), Task::none())
            }
            "navigate" => {
                let page_str = args.get("page").and_then(serde_json::Value::as_str).unwrap_or("");
                let page = match page_str.to_ascii_lowercase().as_str() {
                    "home" | "inicio" => Page::Home,
                    "now" | "nowplaying" | "reproduccion" => Page::NowPlaying,
                    "lyrics" | "letras" => {
                        return (Ok(serde_json::json!({"page": "NowPlaying", "stage": "Lyrics"})), self.update(Message::OpenLyrics));
                    }
                    "albums" | "albumes" => Page::Albums,
                    "tracks" | "canciones" => Page::Tracks,
                    "artists" | "artistas" => Page::Artists,
                    "radio" => Page::Radio,
                    "stream" | "streaming" => Page::Streaming,
                    "queue" | "cola" | "playlists" => Page::Queue,
                    "eq" | "ecualizador" => Page::Eq,
                    "duplicates" | "duplicados" => Page::Duplicates,
                    "settings" | "ajustes" => Page::Settings,
                    other => return (Err(format!("página inválida: '{other}'")), Task::none()),
                };
                let t = self.update(Message::Navigate(page));
                (Ok(serde_json::json!({"page": format!("{page:?}")})), t)
            }
            "raise" => (
                Ok(serde_json::json!({"raised": true})),
                window::oldest().and_then(window::gain_focus),
            ),
            "quit" => {
                self.flush_settings_and_session();
                (Ok(serde_json::json!({"quitting": true})), iced::exit())
            }
            "queue_list" => {
                let cur_path = self.queue.current().map(|t| t.path.as_str());
                let ordered = self.queue.ordered_items();
                let current_index = cur_path
                    .and_then(|cp| ordered.iter().position(|t| t.path == cp));
                let items: Vec<_> = ordered
                    .into_iter()
                    .enumerate()
                    .map(|(i, t)| {
                        serde_json::json!({
                            "index": i,
                            "id": t.id,
                            "title": t.title,
                            "artist": t.artist,
                            "album": t.album,
                            "duration_ms": t.duration_ms,
                            "path": t.path,
                        })
                    })
                    .collect();
                (Ok(serde_json::json!({"current_index": current_index, "items": items})), Task::none())
            }
            "queue_clear" => {
                let t = self.update(Message::ClearQueue);
                (Ok(serde_json::json!({"cleared": true})), t)
            }
            "queue_jump" => {
                let Some(idx) = args.get("index").and_then(serde_json::Value::as_u64) else {
                    return (Err("falta 'index'".into()), Task::none());
                };
                let t = self.update(Message::JumpQueue(idx as usize));
                (Ok(self.status_json()), t)
            }
            "queue_remove" => {
                let Some(idx) = args.get("index").and_then(serde_json::Value::as_u64) else {
                    return (Err("falta 'index'".into()), Task::none());
                };
                let t = self.update(Message::RemoveQueue(idx as usize));
                (Ok(serde_json::json!({"queue_len": self.queue.len()})), t)
            }
            "queue_move" => {
                let Some(from) = args.get("from").and_then(serde_json::Value::as_u64) else {
                    return (Err("falta 'from'".into()), Task::none());
                };
                let Some(to) = args.get("to").and_then(serde_json::Value::as_u64) else {
                    return (Err("falta 'to'".into()), Task::none());
                };
                match self.queue.move_order(from as usize, to as usize) {
                    Ok(()) => {
                        self.sync_upcoming();
                        (Ok(serde_json::json!({"moved": true})), Task::none())
                    }
                    Err(e) => (Err(e.to_string()), Task::none()),
                }
            }
            "queue_add" => match self.resolve_track_arg(args) {
                Ok(track) => {
                    let info = serde_json::json!({"id": track.id, "title": track.title, "artist": track.artist});
                    let t = self.update(Message::EnqueueTrack(track));
                    (Ok(info), t)
                }
                Err(e) => (Err(e), Task::none()),
            },
            "queue_play_next" => match self.resolve_track_arg(args) {
                Ok(track) => {
                    let info = serde_json::json!({"id": track.id, "title": track.title, "artist": track.artist});
                    let t = self.update(Message::PlayNextTrack(track));
                    (Ok(info), t)
                }
                Err(e) => (Err(e), Task::none()),
            },
            "play_track" => match self.resolve_track_arg(args) {
                Ok(track) => {
                    self.play_collection(vec![track], 0);
                    (Ok(self.status_json()), Task::none())
                }
                Err(e) => (Err(e), Task::none()),
            },
            "play_album" => {
                let album = args.get("album").and_then(serde_json::Value::as_str).unwrap_or("");
                let artist = args.get("artist").and_then(serde_json::Value::as_str).unwrap_or("");
                if album.is_empty() {
                    return (Err("falta 'album'".into()), Task::none());
                }
                let tracks = self
                    .db
                    .list_tracks_by_album(album, artist)
                    .unwrap_or_default();
                if tracks.is_empty() {
                    return (Err("álbum no encontrado".into()), Task::none());
                }
                self.play_collection(tracks, 0);
                (Ok(self.status_json()), Task::none())
            }
            "play_artist" => {
                let artist = args.get("artist").and_then(serde_json::Value::as_str).unwrap_or("");
                if artist.is_empty() {
                    return (Err("falta 'artist'".into()), Task::none());
                }
                let tracks = self.db.list_tracks_by_artist(artist).unwrap_or_default();
                if tracks.is_empty() {
                    return (Err("artista no encontrado".into()), Task::none());
                }
                self.play_collection(tracks, 0);
                (Ok(self.status_json()), Task::none())
            }
            "play_playlist" => {
                let playlists = self.db.list_playlists().unwrap_or_default();
                let found = if let Some(id) = args.get("id").and_then(serde_json::Value::as_i64) {
                    playlists.into_iter().find(|p| p.id == id)
                } else if let Some(name) = args.get("name").and_then(serde_json::Value::as_str) {
                    playlists.into_iter().find(|p| p.name.eq_ignore_ascii_case(name))
                } else {
                    None
                };
                let Some(pl) = found else {
                    return (Err("playlist no encontrada".into()), Task::none());
                };
                let tracks = self.db.get_playlist_tracks(pl.id).unwrap_or_default();
                if tracks.is_empty() {
                    return (Err("la playlist está vacía".into()), Task::none());
                }
                self.play_collection(tracks, 0);
                (Ok(self.status_json()), Task::none())
            }
            "radio_play" => {
                let Some(url) = args.get("url").and_then(serde_json::Value::as_str) else {
                    return (Err("falta 'url'".into()), Task::none());
                };
                if !is_http_url(url) {
                    return (Err("URL inválida".into()), Task::none());
                }
                let name = args
                    .get("name")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("Radio")
                    .to_string();
                let art = args
                    .get("artwork_url")
                    .and_then(serde_json::Value::as_str)
                    .filter(|u| is_http_url(u))
                    .map(ToString::to_string);
                self.play_radio_station(RadioStation {
                    id: url.to_string(),
                    name,
                    stream_url: url.to_string(),
                    country: String::new(),
                    tags: String::new(),
                    codec: String::new(),
                    bitrate_kbps: 0,
                    artwork_url: art,
                    source: "Radio".into(),
                    votes: 0,
                });
                (Ok(self.status_json()), Task::none())
            }
            "stream_play" => {
                let Some(url) = args.get("url").and_then(serde_json::Value::as_str) else {
                    return (Err("falta 'url'".into()), Task::none());
                };
                if !is_http_url(url) {
                    return (Err("URL inválida".into()), Task::none());
                }
                let item = StreamingItem {
                    id: url.to_string(),
                    title: args.get("title").and_then(serde_json::Value::as_str).unwrap_or("Stream").to_string(),
                    artist: args.get("artist").and_then(serde_json::Value::as_str).unwrap_or("").to_string(),
                    meta: args.get("album").and_then(serde_json::Value::as_str).unwrap_or("").to_string(),
                    kind: StreamingKind::Track,
                    source: args.get("source").and_then(serde_json::Value::as_str).unwrap_or("Streaming").to_string(),
                    artwork_url: args.get("artwork_url").and_then(serde_json::Value::as_str).filter(|u| is_http_url(u)).map(ToString::to_string),
                    stream_url: Some(url.to_string()),
                    duration_ms: args.get("duration_ms").and_then(serde_json::Value::as_u64),
                    referer: args.get("referer").and_then(serde_json::Value::as_str).map(ToString::to_string),
                    user_agent: args.get("user_agent").and_then(serde_json::Value::as_str).map(ToString::to_string),
                };
                self.play_streaming_track(item);
                (Ok(self.status_json()), Task::none())
            }
            "lyrics_get" => {
                let data = self.lyrics_data.as_ref().map(|d| {
                    serde_json::json!({
                        "found": d.found,
                        "synced": d.synced,
                        "matched_artist": d.matched_artist,
                        "matched_title": d.matched_title,
                        "offset_ms": self.lyrics_offset_ms,
                        "source": self.lyrics_source_label,
                        "raw_lrc": d.raw_lrc,
                        "plain_lines": d.plain_lines,
                    })
                });
                (Ok(serde_json::json!({"lyrics": data, "loading": self.lyrics_loading})), Task::none())
            }
            "toast" => {
                let msg = args.get("msg").and_then(serde_json::Value::as_str).unwrap_or("");
                self.set_toast(msg);
                (Ok(serde_json::json!({"ok": true})), Task::none())
            }
            "scan" => {
                if let Some(dir) = args.get("dir").and_then(serde_json::Value::as_str) {
                    let p = PathBuf::from(dir);
                    if p.is_dir() && !self.ui_settings.music_dirs.iter().any(|d| Path::new(d) == p.as_path()) {
                        self.ui_settings.music_dirs.push(dir.to_string());
                        self.ui_settings.music_dir =
                            self.ui_settings.music_dirs.first().cloned().unwrap_or_default();
                        self.flush_settings_and_session();
                    }
                }
                self.start_scan();
                (Ok(serde_json::json!({"scanning": self.scanning, "folders": self.ui_settings.music_dirs})), Task::none())
            }
            other => (Err(format!("comando IPC desconocido: '{other}'")), Task::none()),
        }
    }

    fn cover_element(
        &self,
        key: Option<&str>,
        label: &str,
        size: f32,
        radius: f32,
    ) -> Element<'_, Message> {
        if let Some(k) = key
            && let Some(handle) = self.covers.get(k)
        {
            img_widget(handle.clone())
                .width(size)
                .height(size)
                .content_fit(ContentFit::Cover)
                .border_radius(radius)
                .into()
        } else {
            canvas(PlaceholderCover::from_label(label, radius))
                .width(size)
                .height(size)
                .into()
        }
    }

    fn view(&self) -> Element<'_, Message> {
        responsive(move |size| self.view_responsive(size)).into()
    }

    fn view_responsive(&self, size: Size) -> Element<'_, Message> {
        let width = size.width;
        let is_mobile = width < 700.0;
        let is_narrow = width < 460.0;
        let is_tablet = (700.0..1040.0).contains(&width);

        let backdrop = canvas(ObsidianBackdrop)
            .width(Length::Fill)
            .height(Length::Fill);

        let grid_cols = if is_narrow {
            1
        } else if is_mobile {
            2
        } else if is_tablet {
            3
        } else {
            4
        };
        let radio_cols = if is_mobile {
            1
        } else if is_tablet {
            2
        } else {
            3
        };

        let content = match self.page {
            Page::Home => self.view_home(is_mobile || is_tablet),
            Page::NowPlaying => self.view_now_playing(is_mobile),
            Page::Albums => self.view_albums(grid_cols, is_mobile),
            Page::Tracks => self.view_tracks(is_mobile),
            Page::Artists => self.view_artists(is_mobile),
            Page::Radio => self.view_radio(radio_cols, is_mobile),
            Page::Streaming => self.view_streaming(grid_cols, is_mobile),
            Page::Queue => self.view_queue_and_playlists(is_mobile),
            Page::Eq => self.view_eq(is_mobile),
            Page::Duplicates => self.view_duplicates(is_mobile),
            Page::Settings => self.view_settings(is_mobile),
        };

        let main_shell = container(
            column![
                self.view_top_pills(is_mobile, width),
                container(content)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .padding(if is_mobile { [4, 12] } else { [6, 22] }),
            ]
            .spacing(if is_mobile { 4 } else { 6 }),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .style(theme::shell_panel_style);

        let foreground: Element<'_, Message> = if is_mobile {
            let top_nav = self.view_mobile_nav();
            let fixed_player = self.view_mobile_player();
            container(
                column![top_nav, main_shell, fixed_player]
                    .spacing(6)
                    .width(Length::Fill)
                    .height(Length::Fill),
            )
            .padding([6, 6])
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
        } else {
            let dock = self.view_floating_dock();
            let upper = row![dock, main_shell]
                .spacing(16)
                .width(Length::Fill)
                .height(Length::Fill);
            let player = self.view_floating_player(width < 940.0);
            container(
                column![upper, player]
                    .spacing(12)
                    .width(Length::Fill)
                    .height(Length::Fill),
            )
            .padding([14, 18])
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
        };

        let ambient_handle = if self.page == Page::NowPlaying && self.ui_settings.backdrop_enabled {
            self.preferred_backdrop_key
                .as_deref()
                .and_then(|k| self.covers.get(k))
                .or_else(|| {
                    self.fallback_backdrop_key
                        .as_deref()
                        .and_then(|k| self.covers.get(k))
                })
        } else {
            None
        };

        let mut layers = if let Some(handle) = ambient_handle {
            stack![
                img_widget(handle.clone())
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .content_fit(ContentFit::Cover),
                container(space::vertical().height(Length::Fill))
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .style(theme::scrim_overlay_style(self.ui_settings.backdrop_darkness)),
            ]
        } else {
            stack![backdrop]
        };
        layers = layers.push(foreground);
        let dl_active = self.active_download_count();
        if dl_active > 0 || self.toast_ticks > 0 {
            let label = if dl_active > 0 {
                format!("Descargas activas: {} · {} (ver cola)", dl_active, truncate(&self.toast, 38))
            } else {
                truncate(&self.toast, 68)
            };
            let badge: Element<'_, Message> = if dl_active > 0 {
                button(
                    row![
                        icon(Icon::Download, 13.0, theme::accent_light()),
                        text(label)
                            .size(theme::fs(11.5))
                            .color(theme::TEXT_PRIMARY),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .padding([7, 14])
                .style(theme::toggle_pill_style(false))
                .on_press(Message::OpenDownloadsQueue)
                .into()
            } else {
                container(
                    text(label)
                        .size(theme::fs(11.5))
                        .color(theme::TEXT_PRIMARY),
                )
                .padding([7, 14])
                .style(theme::info_drawer_style)
                .into()
            };
            layers = layers.push(
                container(badge)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_x(iced::alignment::Horizontal::Center)
                    .align_y(iced::alignment::Vertical::Bottom)
                    .padding(iced::Padding {
                        top: 0.0,
                        right: 12.0,
                        bottom: if is_mobile { 92.0 } else { 116.0 },
                        left: 12.0,
                    }),
            );
        }
        if let Some(modal) = self.view_download_modal() {
            layers = layers.push(modal);
        }
        if let Some(modal) = self.view_playlist_picker_modal() {
            layers = layers.push(modal);
        }
        if self.splash_ticks > 0 {
            let mark_sz = if is_mobile { 128.0 } else { 172.0 };
            let wm_w = if is_mobile { 210.0 } else { 290.0 };
            let splash = button(
                container(
                    column![
                        ainsuca_mark_svg(mark_sz),
                        ainsuca_wordmark_svg(wm_w),
                    ]
                    .spacing(16)
                    .align_x(Alignment::Center),
                )
                .width(Length::Fill)
                .height(Length::Fill)
                .center_x(Length::Fill)
                .center_y(Length::Fill)
                .style(theme::splash_overlay_style),
            )
            .padding(0)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(theme::ghost_icon_button_style)
            .on_press(Message::DismissSplash);
            layers = layers.push(splash);
        }
        layers.width(Length::Fill).height(Length::Fill).into()
    }

    fn view_floating_dock(&self) -> Element<'_, Message> {
        let dock_btn = |kind: Icon, label: &'static str, tooltip_lbl: &'static str, target: Page| {
            let active = self.page == target;
            let ic_color = if active {
                theme::accent_light()
            } else {
                theme::TEXT_SECONDARY
            };
            tip(
                button(
                    column![
                        icon(kind, 20.0, ic_color),
                        text(label).size(9.5).color(if active {
                            theme::TEXT_PRIMARY
                        } else {
                            theme::TEXT_SECONDARY
                        }),
                    ]
                    .spacing(4)
                    .align_x(Alignment::Center)
                    .width(Length::Fill),
                )
                .padding([8, 2])
                .width(68)
                .style(theme::dock_button_style(active))
                .on_press(Message::Navigate(target)),
                tooltip_lbl,
                TipPos::Right,
            )
        };

        container(
            column![
                tip(
                    button(ainsuca_logo_svg(42.0))
                        .padding(0)
                        .style(theme::ghost_icon_button_style)
                        .on_press(Message::Navigate(Page::Home)),
                    t("tip.logo"),
                    TipPos::Right,
                ),
                space::vertical().height(4),
                dock_btn(Icon::Home, t("nav.home"), t("tip.nav_home"), Page::Home),
                dock_btn(Icon::Albums, t("nav.albums"), t("tip.nav_albums"), Page::Albums),
                dock_btn(Icon::Tracks, t("nav.tracks"), t("tip.nav_tracks"), Page::Tracks),
                dock_btn(Icon::Artists, t("nav.artists"), t("tip.nav_artists"), Page::Artists),
                dock_btn(Icon::Stream, t("nav.stream"), t("tip.nav_stream"), Page::Streaming),
                dock_btn(Icon::Radio, t("nav.radio"), t("tip.nav_radio"), Page::Radio),
                space::vertical().height(Length::Fill),
                dock_btn(Icon::Queue, t("nav.queue"), t("tip.nav_queue"), Page::Queue),
                dock_btn(Icon::Eq, t("nav.eq"), t("tip.nav_eq"), Page::Eq),
                dock_btn(Icon::Settings, t("nav.settings"), t("tip.nav_settings"), Page::Settings),
            ]
            .spacing(4)
            .align_x(Alignment::Center),
        )
        .width(86)
        .height(Length::Fill)
        .padding([16, 9])
        .style(theme::floating_dock_style)
        .into()
    }

    fn view_mobile_nav(&self) -> Element<'_, Message> {
        let nav = |kind: Icon, label: &'static str, tooltip_lbl: &'static str, target: Page| {
            let active = self.page == target;
            tip(
                button(
                    column![
                        icon(
                            kind,
                            22.0,
                            if active {
                                theme::accent_light()
                            } else {
                                theme::TEXT_SECONDARY
                            }
                        ),
                        text(label).size(12.0).color(if active {
                            theme::TEXT_PRIMARY
                        } else {
                            theme::TEXT_MUTED
                        }),
                    ]
                    .spacing(3)
                    .align_x(Alignment::Center),
                )
                .padding([9, 14])
                .style(theme::dock_button_style(active))
                .on_press(Message::Navigate(target)),
                tooltip_lbl,
                TipPos::Bottom,
            )
        };

        container(
            scrollable(
                row![
                    tip(
                        button(ainsuca_logo_svg(36.0))
                            .padding(0)
                            .style(theme::ghost_icon_button_style)
                            .on_press(Message::Navigate(Page::Home)),
                        t("tip.logo"),
                        TipPos::Bottom,
                    ),
                    nav(Icon::Home, t("nav.home"), t("tip.nav_home"), Page::Home),
                    nav(Icon::Albums, t("nav.albums"), t("tip.nav_albums"), Page::Albums),
                    nav(Icon::Tracks, t("nav.tracks"), t("tip.nav_tracks"), Page::Tracks),
                    nav(Icon::Artists, t("nav.artists"), t("tip.nav_artists"), Page::Artists),
                    nav(Icon::Stream, t("nav.stream"), t("tip.nav_stream"), Page::Streaming),
                    nav(Icon::Radio, t("nav.radio"), t("tip.nav_radio"), Page::Radio),
                    nav(Icon::Queue, t("nav.queue"), t("tip.nav_queue"), Page::Queue),
                    nav(Icon::Eq, t("nav.eq"), t("tip.nav_eq"), Page::Eq),
                    nav(Icon::Settings, t("nav.settings"), t("tip.nav_settings"), Page::Settings),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .direction(scrollable::Direction::Horizontal(
                scrollable::Scrollbar::hidden(),
            )),
        )
        .width(Length::Fill)
        .padding([8, 10])
        .style(theme::floating_dock_style)
        .into()
    }

    fn view_top_pills(&self, is_mobile: bool, width: f32) -> Element<'_, Message> {
        let is_compact = width < 960.0;
        let (search_val, search_placeholder) = match self.page {
            Page::Radio => (&self.radio_query, t("search.radio")),
            Page::Streaming => (&self.streaming_query, t("search.stream")),
            _ => (&self.search_query, t("search.library")),
        };

        let search = tip(
            container(
                row![
                    icon(Icon::Search, 15.0, theme::TEXT_MUTED),
                    text_input(search_placeholder, search_val)
                        .id(self.search_id.clone())
                        .on_input(Message::SearchChanged)
                        .on_submit(Message::SubmitSearch)
                        .padding([7, 4])
                        .size(13)
                        .width(Length::Fill)
                        .style(theme::search_inner_input_style),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([0, 10])
            .width(if is_mobile {
                Length::Fill
            } else if is_compact {
                Length::Fixed(190.0)
            } else {
                Length::Fixed(264.0)
            })
            .style(theme::glass_chip_style),
            t("tip.search"),
            TipPos::Bottom,
        );

        if is_mobile {
            return container(search).padding([4, 8]).into();
        }

        let pill = |label: &'static str, tooltip_lbl: &'static str, target: Page| {
            tip(
                button(text(label).size(13))
                    .padding([8, 16])
                    .style(theme::filter_pill_style(self.page == target))
                    .on_press(Message::Navigate(target)),
                tooltip_lbl,
                TipPos::Bottom,
            )
        };

        let left_pills: Element<'_, Message> = match self.page {
            Page::Radio => {
                let mut r = row![].spacing(6);
                for &(cat, label) in RADIO_CATEGORIES.iter().take(6) {
                    r = r.push(tip(
                        button(text(label).size(12))
                            .padding([7, 13])
                            .style(theme::filter_pill_style(self.radio_category == cat))
                            .on_press(Message::SelectRadioCategory(cat)),
                        t("tip.radio_cat"),
                        TipPos::Bottom,
                    ));
                }
                r.into()
            }
            Page::Streaming => {
                let mut r = row![
                    tip(
                        button(text(t("nav.explore")).size(12))
                            .padding([7, 13])
                            .style(theme::filter_pill_style(self.extra_stream_mode == 1))
                            .on_press(Message::OpenCatalogExplore),
                        t("tip.stream_explore"),
                        TipPos::Bottom,
                    ),
                    tip(
                        button(text("MusicMP3").size(12))
                            .padding([7, 13])
                            .style(theme::filter_pill_style(
                                self.extra_stream_mode == 0 && self.streaming_source == StreamingSource::MusicMp3
                            ))
                            .on_press(Message::SelectStreamingSource(StreamingSource::MusicMp3)),
                        t("tip.stream_musicmp3"),
                        TipPos::Bottom,
                    ),
                    tip(
                        button(text("Comunidad").size(12))
                            .padding([7, 13])
                            .style(theme::filter_pill_style(self.extra_stream_mode == 2))
                            .on_press(Message::OpenSoundCloudMode),
                        t("tip.stream_soundcloud"),
                        TipPos::Bottom,
                    ),
                    tip(
                        button(text("Audius").size(12))
                            .padding([7, 13])
                            .style(theme::filter_pill_style(
                                self.extra_stream_mode == 0 && self.streaming_source == StreamingSource::Audius
                            ))
                            .on_press(Message::SelectStreamingSource(StreamingSource::Audius)),
                        t("tip.stream_audius"),
                        TipPos::Bottom,
                    ),
                    tip(
                        button(text("HearThis").size(12))
                            .padding([7, 13])
                            .style(theme::filter_pill_style(
                                self.extra_stream_mode == 0 && self.streaming_source == StreamingSource::HearThis
                            ))
                            .on_press(Message::SelectStreamingSource(StreamingSource::HearThis)),
                        t("tip.stream_hearthis"),
                        TipPos::Bottom,
                    ),
                    tip(
                        button(text("Archive.org").size(12))
                            .padding([7, 13])
                            .style(theme::filter_pill_style(
                                self.extra_stream_mode == 0 && self.streaming_source == StreamingSource::Archive
                            ))
                            .on_press(Message::SelectStreamingSource(StreamingSource::Archive)),
                        t("tip.stream_archive"),
                        TipPos::Bottom,
                    ),
                ]
                .spacing(6);
                if is_plugin_active("yt-dlp") {
                    r = r.push(tip(
                        button(text("Externo").size(12))
                            .padding([7, 13])
                            .style(theme::filter_pill_style(self.extra_stream_mode == 3))
                            .on_press(Message::OpenYtMusicMode),
                        t("tip.stream_ytmusic"),
                        TipPos::Bottom,
                    ));
                }
                r.into()
            }
            Page::NowPlaying => row![
                tip(
                    button(
                        row![
                            icon(Icon::ArrowLeft, 14.0, theme::TEXT_PRIMARY),
                            text(t("nav.back")).size(12),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center)
                    )
                    .padding([7, 14])
                    .style(theme::toggle_pill_style(false))
                    .on_press(Message::Navigate(self.prev_page)),
                    t("tip.back"),
                    TipPos::Bottom,
                ),
                tip(
                    button(
                        row![
                            icon(
                                Icon::Disc,
                                14.0,
                                if self.stage_mode == StageMode::Cover {
                                    theme::INK_ON_LIGHT
                                } else {
                                    theme::TEXT_PRIMARY
                                }
                            ),
                            text(t("nav.cover")).size(12),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center)
                    )
                    .padding([7, 14])
                    .style(theme::filter_pill_style(self.stage_mode == StageMode::Cover))
                    .on_press(Message::SetStageMode(StageMode::Cover)),
                    t("tip.stage_cover"),
                    TipPos::Bottom,
                ),
                tip(
                    button(
                        row![
                            icon(
                                Icon::Visuals,
                                14.0,
                                if self.stage_mode == StageMode::Visuals {
                                    theme::INK_ON_LIGHT
                                } else {
                                    theme::TEXT_PRIMARY
                                }
                            ),
                            text(t("nav.visuals")).size(12),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center)
                    )
                    .padding([7, 14])
                    .style(theme::filter_pill_style(self.stage_mode == StageMode::Visuals))
                    .on_press(Message::SetStageMode(StageMode::Visuals)),
                    t("tip.stage_visuals"),
                    TipPos::Bottom,
                ),
                tip(
                    button(
                        row![
                            icon(
                                Icon::Lyrics,
                                14.0,
                                if self.stage_mode == StageMode::Lyrics {
                                    theme::INK_ON_LIGHT
                                } else {
                                    theme::TEXT_PRIMARY
                                }
                            ),
                            text(t("nav.lyrics")).size(12),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center)
                    )
                    .padding([7, 14])
                    .style(theme::filter_pill_style(self.stage_mode == StageMode::Lyrics))
                    .on_press(Message::SetStageMode(StageMode::Lyrics)),
                    t("tip.stage_lyrics"),
                    TipPos::Bottom,
                ),
                tip(
                    button(
                        row![
                            icon(
                                Icon::Info,
                                14.0,
                                if self.show_info_drawer {
                                    theme::accent_light()
                                } else {
                                    theme::TEXT_SECONDARY
                                }
                            ),
                            text("Info").size(12),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center)
                    )
                    .padding([7, 14])
                    .style(theme::toggle_pill_style(self.show_info_drawer))
                    .on_press(Message::ToggleInfoDrawer),
                    t("tip.info"),
                    TipPos::Bottom,
                ),
            ]
            .spacing(6)
            .into(),
            _ => row![
                pill(t("nav.home"), t("tip.nav_home"), Page::Home),
                pill(t("nav.albums"), t("tip.nav_albums"), Page::Albums),
                pill(t("nav.tracks"), t("tip.nav_tracks"), Page::Tracks),
                pill(t("nav.artists"), t("tip.nav_artists"), Page::Artists),
                pill(t("nav.duplicates"), t("tip.nav_duplicates"), Page::Duplicates),
            ]
            .spacing(6)
            .into(),
        };

        let gb = self.stats.total_size_bytes as f64 / 1_073_741_824.0;
        let status_chip = container(
            text(format!(
                "Ainsuca · {} {} · {gb:.1} GiB",
                self.stats.total_tracks,
                t("settings.kpi_tracks").to_lowercase()
            ))
            .size(12)
            .color(theme::TEXT_SECONDARY),
        )
        .padding([8, 14])
        .style(theme::glass_chip_style);

        let left_scroll = scrollable(left_pills).direction(scrollable::Direction::Horizontal(
            scrollable::Scrollbar::hidden(),
        ));

        let mut bar = row![
            container(left_scroll).width(Length::Fill),
            search,
        ]
        .spacing(10)
        .padding([16, 22])
        .align_y(Alignment::Center);
        if !is_compact {
            bar = bar.push(status_chip);
        }
        bar.into()
    }

    /// Escenario centrado "En reproducción" con fondo ambiental difuminado, Portada, Visuales, Letras e Info.
    fn view_now_playing(&self, is_mobile: bool) -> Element<'_, Message> {
        let mode_bar = if is_mobile {
            row![
                button(text("Portada").size(12))
                    .padding([6, 11])
                    .style(theme::filter_pill_style(self.stage_mode == StageMode::Cover))
                    .on_press(Message::SetStageMode(StageMode::Cover)),
                button(text("Visuales").size(12))
                    .padding([6, 11])
                    .style(theme::filter_pill_style(self.stage_mode == StageMode::Visuals))
                    .on_press(Message::SetStageMode(StageMode::Visuals)),
                button(text("Letras").size(12))
                    .padding([6, 11])
                    .style(theme::filter_pill_style(self.stage_mode == StageMode::Lyrics))
                    .on_press(Message::SetStageMode(StageMode::Lyrics)),
                button(text("Info").size(12))
                    .padding([6, 11])
                    .style(theme::toggle_pill_style(self.show_info_drawer))
                    .on_press(Message::ToggleInfoDrawer),
            ]
            .spacing(6)
        } else {
            row![]
        };

        let Some(meta) = &self.now_playing else {
            return container(
                column![
                    mode_bar,
                    canvas(PlaceholderCover::from_label("A", 24.0))
                        .width(if is_mobile { 220.0 } else { 280.0 })
                        .height(if is_mobile { 220.0 } else { 280.0 }),
                    text("Nada en reproducción")
                        .size(22)
                        .color(theme::TEXT_PRIMARY),
                    text("Elige un álbum, una canción, una emisora o un stream para abrir el escenario.")
                        .size(13)
                        .color(theme::TEXT_SECONDARY),
                ]
                .spacing(16)
                .align_x(Alignment::Center),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .into();
        };

        let is_playing = self.snap.state == PlaybackState::Playing;
        let cover_size = if is_mobile { 236.0 } else { 320.0 };

        let center_stage: Element<'_, Message> = match self.stage_mode {
            StageMode::Cover => container(self.cover_element(
                meta.cover_key.as_deref(),
                &meta.cover_fallback,
                cover_size,
                22.0,
            ))
            .width(Length::Fill)
            .center_x(Length::Fill)
            .padding([8, 0])
            .into(),
            StageMode::Visuals => container(
                canvas(AudioVisualizer {
                    frame_data: &self.snap.visualizer,
                    phase: self.pulse_phase,
                    playing: is_playing,
                })
                .width(Length::Fill)
                .height(if is_mobile { 260.0 } else { 380.0 }),
            )
            .width(Length::Fill)
            .max_width(860.0)
            .into(),
            StageMode::Lyrics => self.view_lyrics_panel(meta, is_mobile),
        };

        let badge_color = if meta.is_live {
            theme::ACCENT_CORAL
        } else if meta.is_remote {
            theme::ACCENT_EMERALD
        } else {
            theme::accent_light()
        };

        let mut layout_col = column![
            mode_bar,
            center_stage,
            column![
                text(&meta.title)
                    .size(theme::fs(if is_mobile { 21.0 } else { 30.0 }))
                    .color(theme::TEXT_PRIMARY),
                row![
                    text(&meta.subtitle)
                        .size(theme::fs(if is_mobile { 12.5 } else { 15.0 }))
                        .color(theme::TEXT_SECONDARY),
                    container(text(&meta.badge).size(10).color(badge_color))
                        .padding([2, 8])
                        .style(theme::pill_container_style(badge_color)),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            ]
            .spacing(5)
            .align_x(Alignment::Center),
        ]
        .spacing(14)
        .align_x(Alignment::Center)
        .width(Length::Fill);

        if let Some(uid) = self.current_track_uid() {
            layout_col = layout_col.push(self.view_reaction_buttons(
                &uid,
                false,
                Message::ReactCurrent("fav"),
                Message::ReactCurrent("like"),
                Message::ReactCurrent("dislike"),
            ));
        }

        if let Some(ref st_item) = self.current_streaming_item {
            layout_col = layout_col.push(
                button(
                    row![
                        icon(Icon::Download, 14.0, theme::accent_light()),
                        text("Descargar canción").size(theme::fs(12.0)),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .padding([7, 14])
                .style(theme::toggle_pill_style(false))
                .on_press(Message::OpenDownloadModal(st_item.clone())),
            );
        }

        if is_mobile {
            if self.show_info_drawer {
                layout_col = layout_col.push(self.view_info_drawer(meta, true));
            }
            return scrollable(
                container(layout_col)
                    .width(Length::Fill)
                    .center_x(Length::Fill)
                    .padding([8, 10]),
            )
            .style(theme::clean_scrollable_style)
            .height(Length::Fill)
            .into();
        }

        let main_stage = scrollable(
            container(layout_col)
                .width(Length::Fill)
                .center_x(Length::Fill)
                .padding([8, 12]),
        )
        .style(theme::clean_scrollable_style)
        .width(Length::Fill)
        .height(Length::Fill);

        if self.show_info_drawer {
            row![main_stage, self.view_info_drawer(meta, false)]
                .spacing(18)
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
        } else {
            main_stage.into()
        }
    }

    fn view_info_drawer(&self, meta: &NowPlayingMeta, is_mobile: bool) -> Element<'_, Message> {
        let header = row![
            text("Artista y álbum")
                .size(14)
                .color(theme::TEXT_PRIMARY)
                .width(Length::Fill),
            button(icon(Icon::Close, 14.0, theme::TEXT_SECONDARY))
                .padding(4)
                .style(theme::ghost_icon_button_style)
                .on_press(Message::ToggleInfoDrawer),
        ]
        .align_y(Alignment::Center);

        let body: Element<'_, Message> = if meta.is_live {
            text("Información editorial no disponible para emisoras de radio en vivo.")
                .size(13)
                .color(theme::TEXT_MUTED)
                .into()
        } else if self.rich_info_loading && self.rich_info.is_none() {
            text("Buscando fotos y biografía editorial…")
                .size(13)
                .color(theme::accent_light())
                .into()
        } else if let Some(info) = &self.rich_info {
            let art_key = format!("art:{}", normalize_key_part(&info.artist_name));
            let art_img_key = self
                .covers
                .get(&art_key)
                .map(|_| art_key.as_str())
                .or(meta.cover_key.as_deref());
            let alb_key = format!(
                "alburl:{}::{}",
                normalize_key_part(&info.artist_name),
                normalize_key_part(&info.album_title)
            );
            let alb_img_key = self
                .covers
                .get(&alb_key)
                .map(|_| alb_key.as_str())
                .or(meta.cover_key.as_deref());

            let mut col = column![
                row![
                    self.cover_element(art_img_key, &info.artist_name, 74.0, 999.0),
                    column![
                        text(&info.artist_name)
                            .size(17)
                            .color(theme::TEXT_PRIMARY),
                        text(
                            info.artist_source
                                .as_deref()
                                .unwrap_or("Sin biografía en Wikipedia")
                        )
                        .size(11)
                        .color(theme::TEXT_MUTED),
                    ]
                    .spacing(3)
                    .width(Length::Fill),
                ]
                .spacing(12)
                .align_y(Alignment::Center),
            ]
            .spacing(14);

            if let Some(ref bio) = info.artist_bio {
                col = col.push(
                    text(bio)
                        .size(12.5)
                        .color(theme::TEXT_SECONDARY),
                );
            }

            if !info.album_title.is_empty() {
                col = col.push(
                    row![
                        self.cover_element(alb_img_key, &info.album_title, 54.0, 10.0),
                        column![
                            text(&info.album_title)
                                .size(14)
                                .color(theme::TEXT_PRIMARY),
                            text(
                                info.album_source
                                    .as_deref()
                                    .unwrap_or("Álbum")
                            )
                            .size(11)
                            .color(theme::TEXT_MUTED),
                        ]
                        .spacing(2)
                        .width(Length::Fill),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                );
                if let Some(ref sum) = info.album_summary {
                    col = col.push(
                        text(sum)
                            .size(12)
                            .color(theme::TEXT_SECONDARY),
                    );
                }
            }
            if info.artist_bio.is_none() && info.album_summary.is_none() {
                col = col.push(
                    button(text("Reintentar búsqueda").size(12))
                        .padding([6, 12])
                        .style(theme::toggle_pill_style(false))
                        .on_press(Message::RetryRichInfo),
                );
            }
            col.into()
        } else {
            column![
                text("No se encontró información adicional.")
                    .size(13)
                    .color(theme::TEXT_MUTED),
                button(text("Buscar información").size(12))
                    .padding([6, 12])
                    .style(theme::toggle_pill_style(false))
                    .on_press(Message::RetryRichInfo),
            ]
            .spacing(10)
            .into()
        };

        let drawer = container(
            column![
                header,
                scrollable(body)
                    .style(theme::clean_scrollable_style)
                    .height(if is_mobile {
                        Length::Shrink
                    } else {
                        Length::Fill
                    }),
            ]
            .spacing(14),
        )
        .padding(18)
        .width(if is_mobile {
            Length::Fill
        } else {
            Length::Fixed(316.0)
        })
        .height(if is_mobile {
            Length::Shrink
        } else {
            Length::Fill
        })
        .style(theme::info_drawer_style);

        drawer.into()
    }

    fn view_lyrics_panel(&self, meta: &NowPlayingMeta, is_mobile: bool) -> Element<'_, Message> {
        let stage_h = if is_mobile { 300.0 } else { 420.0 };
        let synced_now = self.lyrics_data.as_ref().is_some_and(|d| d.synced);

        // Barra mínima y abierta de herramientas de letra (buscar otra, editar, sincronizar).
        let mut tools = row![
            button(
                row![
                    icon(Icon::Search, 13.0, theme::TEXT_SECONDARY),
                    text("Buscar otra").size(11.5),
                ]
                .spacing(5)
                .align_y(Alignment::Center)
            )
            .padding([5, 10])
            .style(theme::toggle_pill_style(self.lyrics_search_open))
            .on_press(Message::ToggleLyricsSearch),
            button(
                row![
                    icon(Icon::Edit, 13.0, theme::TEXT_SECONDARY),
                    text(if self.lyrics_editing {
                        "Cerrar editor"
                    } else {
                        "Editar"
                    })
                    .size(11.5),
                ]
                .spacing(5)
                .align_y(Alignment::Center)
            )
            .padding([5, 10])
            .style(theme::toggle_pill_style(self.lyrics_editing))
            .on_press(Message::ToggleLyricsEdit),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        if synced_now && !self.lyrics_editing && !self.lyrics_search_open {
            tools = tools
                .push(space::horizontal().width(6))
                .push(
                    button(text("-0.5s").size(11))
                        .padding([5, 8])
                        .style(theme::ghost_icon_button_style)
                        .on_press(Message::AdjustLyricsOffset(-500)),
                )
                .push(
                    button(text("-0.1s").size(11))
                        .padding([5, 8])
                        .style(theme::ghost_icon_button_style)
                        .on_press(Message::AdjustLyricsOffset(-100)),
                )
                .push(
                    button(
                        text(format!("Sync {:+.1}s", self.lyrics_offset_ms as f32 / 1000.0))
                            .size(11)
                            .color(if self.lyrics_offset_ms != 0 {
                                theme::accent_light()
                            } else {
                                theme::TEXT_MUTED
                            }),
                    )
                    .padding([5, 8])
                    .style(theme::ghost_icon_button_style)
                    .on_press(Message::AdjustLyricsOffset(0)),
                )
                .push(
                    button(text("+0.1s").size(11))
                        .padding([5, 8])
                        .style(theme::ghost_icon_button_style)
                        .on_press(Message::AdjustLyricsOffset(100)),
                )
                .push(
                    button(text("+0.5s").size(11))
                        .padding([5, 8])
                        .style(theme::ghost_icon_button_style)
                        .on_press(Message::AdjustLyricsOffset(500)),
                );
        }
        if self.lyrics_is_saved && !self.lyrics_editing {
            if self.confirm_reset_lyrics {
                tools = tools
                    .push(text("¿Restablecer?").size(11).color(theme::ACCENT_CORAL))
                    .push(
                        button(text("Cancelar").size(11))
                            .padding([5, 8])
                            .style(theme::ghost_icon_button_style)
                            .on_press(Message::CancelResetLyrics),
                    )
                    .push(
                        button(text("Sí, restablecer").size(11).color(theme::ACCENT_CORAL))
                            .padding([5, 8])
                            .style(theme::toggle_pill_style(false))
                            .on_press(Message::ConfirmResetSavedLyrics),
                    );
            } else {
                tools = tools.push(
                    button(text("Restablecer").size(11).color(theme::TEXT_MUTED))
                        .padding([5, 9])
                        .style(theme::ghost_icon_button_style)
                        .on_press(Message::ResetSavedLyrics),
                );
            }
        }

        let source_caption = if !self.lyrics_source_label.is_empty() {
            text(truncate(&self.lyrics_source_label, 54))
                .size(11)
                .color(theme::TEXT_MUTED)
        } else {
            text("").size(11)
        };

        let toolbar_scroll = scrollable(tools).direction(scrollable::Direction::Horizontal(
            scrollable::Scrollbar::hidden(),
        ));

        let body: Element<'_, Message> = if meta.is_live {
            container(
                text("Las letras sincronizadas no están disponibles para emisoras en vivo.")
                    .size(14)
                    .color(theme::TEXT_MUTED),
            )
            .width(Length::Fill)
            .height(stage_h)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .into()
        } else if self.lyrics_search_open {
            let search_bar = row![
                text_input("Artista y canción…", &self.lyrics_search_query)
                    .on_input(Message::LyricsSearchChanged)
                    .on_submit(Message::SubmitLyricsSearch)
                    .padding([9, 12])
                    .size(13)
                    .width(Length::Fill)
                    .style(theme::search_input_style),
                button(text("Buscar").size(12))
                    .padding([9, 16])
                    .style(theme::hero_cta_button_style)
                    .on_press(Message::SubmitLyricsSearch),
            ]
            .spacing(8)
            .align_y(Alignment::Center);

            let results: Element<'_, Message> = if self.lyrics_candidates_loading {
                container(
                    text("Buscando coincidencias en LRCLIB…")
                        .size(14)
                        .color(theme::accent_light()),
                )
                .padding(24)
                .into()
            } else if let Some(ref err) = self.lyrics_candidates_error {
                text(format!("Error buscando en LRCLIB: {err}"))
                    .size(13)
                    .color(theme::ACCENT_CORAL)
                    .into()
            } else if self.lyrics_candidates.is_empty() {
                text("No hay resultados. Prueba ajustando artista o título.")
                    .size(13)
                    .color(theme::TEXT_MUTED)
                    .into()
            } else {
                let mut list = column![].spacing(4);
                for cand in &self.lyrics_candidates {
                    let dur_txt = cand
                        .duration_secs
                        .map(|s| format_ms(s * 1000))
                        .unwrap_or_default();
                    let sync_color = if cand.synced {
                        theme::ACCENT_EMERALD
                    } else {
                        theme::TEXT_MUTED
                    };
                    list = list.push(
                        button(
                            row![
                                column![
                                    text(truncate(&cand.matched_title, 40))
                                        .size(14)
                                        .color(theme::TEXT_PRIMARY),
                                    text(format!(
                                        "{}{}",
                                        cand.matched_artist,
                                        if cand.matched_album.is_empty() {
                                            String::new()
                                        } else {
                                            format!(" · {}", truncate(&cand.matched_album, 28))
                                        }
                                    ))
                                    .size(11.5)
                                    .color(theme::TEXT_SECONDARY),
                                ]
                                .spacing(2)
                                .width(Length::Fill),
                                text(dur_txt).size(11).color(theme::TEXT_MUTED),
                                container(
                                    text(if cand.synced { "SYNC" } else { "PLANA" })
                                        .size(9.5)
                                        .color(sync_color)
                                )
                                .padding([2, 7])
                                .style(theme::pill_container_style(sync_color)),
                            ]
                            .spacing(10)
                            .align_y(Alignment::Center),
                        )
                        .padding([9, 12])
                        .width(Length::Fill)
                        .style(theme::row_button_style(false))
                        .on_press(Message::PickLyricsCandidate(cand.clone())),
                    );
                }
                scrollable(list)
                    .style(theme::clean_scrollable_style)
                    .height(Length::Fill)
                    .into()
            };

            column![search_bar, results]
                .spacing(12)
                .width(Length::Fill)
                .height(stage_h)
                .into()
        } else if self.lyrics_editing {
            let editor = text_editor(&self.lyrics_editor_content)
                .on_action(Message::LyricsEditorAction)
                .placeholder("Pega o escribe la letra aquí (soporta [mm:ss.xx] al inicio de cada línea)…")
                .height(Length::Fill)
                .padding(14)
                .size(13.5)
                .style(theme::editor_style);

            let actions = row![
                button(
                    row![
                        icon(Icon::Visuals, 13.0, theme::accent_light()),
                        text(format!("Marcar {}", format_ms(self.snap.position_ms))).size(12),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center)
                )
                .padding([7, 13])
                .style(theme::toggle_pill_style(true))
                .on_press(Message::StampLyricTime),
                space::horizontal().width(Length::Fill),
                button(text("Cancelar").size(12))
                    .padding([7, 13])
                    .style(theme::ghost_icon_button_style)
                    .on_press(Message::ToggleLyricsEdit),
                button(
                    row![
                        icon(Icon::Check, 13.0, theme::INK_ON_LIGHT),
                        text("Guardar").size(12),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center)
                )
                .padding([7, 15])
                .style(theme::hero_cta_button_style)
                .on_press(Message::SaveLyrics),
            ]
            .spacing(8)
            .align_y(Alignment::Center);

            column![
                text("Sitúa el cursor en una línea y pulsa «Marcar» mientras suena para sincronizarla.")
                    .size(11.5)
                    .color(theme::TEXT_MUTED),
                editor,
                actions,
            ]
            .spacing(10)
            .width(Length::Fill)
            .height(stage_h)
            .into()
        } else if self.lyrics_loading {
            container(
                text("Buscando letra en LRCLIB…")
                    .size(15)
                    .color(theme::accent_light()),
            )
            .width(Length::Fill)
            .height(stage_h)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .into()
        } else if let Some(err) = &self.lyrics_error {
            container(
                column![
                    text(format!("No se pudo consultar LRCLIB: {err}"))
                        .size(13)
                        .color(theme::ACCENT_CORAL),
                    button(text("Reintentar").size(12))
                        .padding([7, 14])
                        .style(theme::toggle_pill_style(false))
                        .on_press(Message::RetryLyrics),
                ]
                .spacing(10)
                .align_x(Alignment::Center),
            )
            .width(Length::Fill)
            .height(stage_h)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .into()
        } else if let Some(data) = &self.lyrics_data
            && data.found
        {
            let top_pad = (self.lyrics_viewport_h * 0.40).max(90.0);
            let bottom_pad = (self.lyrics_viewport_h * 0.50).max(120.0);
            let mut lines_col = column![space::vertical().height(top_pad)]
                .spacing(lyrics_layout::LYRICS_SPACING)
                .width(Length::Fill)
                .align_x(Alignment::Center);

            if data.synced {
                let eff_pos =
                    (self.snap.position_ms as i64 - self.lyrics_offset_ms).max(0) as u64;
                let active_idx = data
                    .cues
                    .iter()
                    .rposition(|c| c.time_ms <= eff_pos)
                    .unwrap_or(0);
                for (i, cue) in data.cues.iter().enumerate() {
                    let is_active = i == active_idx;
                    let distance = i.abs_diff(active_idx);
                    let font_sz =
                        lyrics_layout::cue_font_size(distance, is_mobile, self.ui_settings.font_scale);
                    let color = if is_active {
                        theme::accent_light()
                    } else if distance == 1 {
                        Color::from_rgba(0.96, 0.94, 0.91, 0.80)
                    } else if distance == 2 {
                        theme::TEXT_SECONDARY
                    } else {
                        theme::TEXT_MUTED
                    };
                    let seek_target = ((cue.time_ms as i64) + self.lyrics_offset_ms).max(0) as u64;
                    let line_inner: Element<'_, Message> = if is_active {
                        row![
                            text(&cue.text)
                                .size(font_sz)
                                .line_height(lyrics_layout::LYRICS_LINE_HEIGHT_REL)
                                .color(color)
                                .width(Length::Fill),
                            text(format_ms(seek_target))
                                .size(10)
                                .color(Color {
                                    a: 0.55,
                                    ..theme::accent_light()
                                }),
                        ]
                        .spacing(10)
                        .align_y(Alignment::Center)
                        .into()
                    } else {
                        text(&cue.text)
                            .size(font_sz)
                            .line_height(lyrics_layout::LYRICS_LINE_HEIGHT_REL)
                            .color(color)
                            .width(Length::Fill)
                            .into()
                    };
                    lines_col = lines_col.push(
                        button(line_inner)
                            .padding([
                                lyrics_layout::LYRICS_PAD_V,
                                lyrics_layout::LYRICS_PAD_H,
                            ])
                            .width(Length::Fill)
                            .style(theme::lyric_line_button_style)
                            .on_press(Message::SeekMs(seek_target)),
                    );
                }
            } else {
                for line in &data.plain_lines {
                    lines_col = lines_col.push(
                        text(line)
                            .size(theme::fs(if is_mobile { 15.0 } else { 17.0 }))
                            .line_height(lyrics_layout::LYRICS_LINE_HEIGHT_REL)
                            .color(theme::TEXT_PRIMARY)
                            .width(Length::Fill),
                    );
                }
            }
            lines_col = lines_col.push(space::vertical().height(bottom_pad));

            scrollable(lines_col)
                .id(self.lyrics_scroll_id.clone())
                .on_scroll(Message::LyricsScrolled)
                .style(theme::clean_scrollable_style)
                .width(Length::Fill)
                .height(stage_h)
                .into()
        } else {
            container(
                column![
                    text("No se encontraron letras para esta canción.")
                        .size(14)
                        .color(theme::TEXT_MUTED),
                    row![
                        button(text("Buscar manualmente").size(12))
                            .padding([7, 14])
                            .style(theme::hero_cta_button_style)
                            .on_press(Message::ToggleLyricsSearch),
                        button(text("Escribir letra").size(12))
                            .padding([7, 14])
                            .style(theme::toggle_pill_style(false))
                            .on_press(Message::ToggleLyricsEdit),
                    ]
                    .spacing(10),
                ]
                .spacing(12)
                .align_x(Alignment::Center),
            )
            .width(Length::Fill)
            .height(stage_h)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .into()
        };

        column![
            body,
            row![toolbar_scroll, space::horizontal().width(Length::Fill), source_caption]
                .spacing(10)
                .align_y(Alignment::Center)
                .width(Length::Fill),
        ]
        .spacing(10)
        .width(Length::Fill)
        .max_width(760.0)
        .into()
    }

    /// Vista "Inicio" Bento inspirada en Obsidian Glass (EclipseTV), adaptable a vertical/móvil.
    fn view_home(&self, stacked: bool) -> Element<'_, Message> {
        let showcase = self.home_showcase_albums();
        let hero_opt = showcase
            .get(self.hero_index % showcase.len().max(1))
            .or_else(|| self.albums.first());

        let mut destacados = column![
            text("Destacados Hi-Fi")
                .size(15)
                .color(theme::TEXT_PRIMARY)
        ]
        .spacing(12);
        for a in showcase.iter().skip(1).take(2) {
            let key = Self::album_cover_key(a);
            destacados = destacados.push(
                button(
                    row![
                        self.cover_element(Some(&key), &a.album, 66.0, 14.0),
                        column![
                            text(truncate(&a.album, 20))
                                .size(14)
                                .color(theme::TEXT_PRIMARY),
                            text(truncate(&a.artist, 22))
                                .size(12)
                                .color(theme::TEXT_SECONDARY),
                            container(
                                text(format!(
                                    "{} · {}",
                                    a.format.to_uppercase(),
                                    track_count_label(a.track_count)
                                ))
                                .size(10)
                                .color(theme::accent_light())
                            )
                            .padding([2, 8])
                            .style(theme::pill_container_style(theme::accent())),
                        ]
                        .spacing(4)
                        .width(Length::Fill),
                    ]
                    .spacing(12)
                    .align_y(Alignment::Center),
                )
                .padding(10)
                .width(Length::Fill)
                .style(theme::media_card_button_style)
                .on_press(Message::OpenAlbum {
                    album: a.album.clone(),
                    artist: a.artist.clone(),
                }),
            );
        }
        let destacados_card = container(destacados)
            .padding(18)
            .width(Length::Fill)
            .style(theme::bento_card_style);

        let mut continuar = column![
            text("Continuar / Sugeridos")
                .size(15)
                .color(theme::TEXT_PRIMARY)
        ]
        .spacing(10);
        for t in self.featured_tracks.iter().take(4) {
            let key = format!("alb:{}::{}", t.artist, t.album);
            let meta_line = if t.play_count > 0 {
                format!("{} · {} rep.", truncate(&t.artist, 18), t.play_count)
            } else {
                format!("{} · {}", truncate(&t.artist, 18), t.format.to_uppercase())
            };
            continuar = continuar.push(
                button(
                    row![
                        self.cover_element(Some(&key), &t.album, 44.0, 10.0),
                        column![
                            text(truncate(&t.title, 22))
                                .size(13)
                                .color(theme::TEXT_PRIMARY),
                            text(meta_line)
                                .size(11)
                                .color(theme::TEXT_MUTED),
                        ]
                        .spacing(3)
                        .width(Length::Fill),
                        text(format_ms(t.duration_ms))
                            .size(11)
                            .color(theme::TEXT_SECONDARY),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                )
                .padding(8)
                .width(Length::Fill)
                .style(theme::row_button_style(false))
                .on_press(Message::PlayTrack(t.clone())),
            );
        }
        let continuar_card = container(continuar)
            .padding(18)
            .width(Length::Fill)
            .style(theme::bento_card_style);

        let hero_card: Element<'_, Message> = if let Some(hero) = hero_opt {
            let key = Self::album_cover_key(hero);
            let info = column![
                container(
                    text(format!(
                        "COLECCIÓN LOCAL · {}",
                        hero.format.to_uppercase()
                    ))
                    .size(10)
                    .color(theme::accent_light())
                )
                .padding([4, 10])
                .style(theme::pill_container_style(theme::accent())),
                text(truncate(&hero.album, 26))
                    .size(if stacked { 24 } else { 32 })
                    .color(theme::TEXT_PRIMARY),
                text(format!(
                    "{} · {}{}",
                    hero.artist,
                    hero.year.map(|y| format!("{y} · ")).unwrap_or_default(),
                    track_count_label(hero.track_count)
                ))
                .size(13)
                .color(theme::TEXT_SECONDARY),
                space::vertical().height(6),
                row![
                    button(
                        row![
                            icon(Icon::Play, 15.0, theme::INK_ON_LIGHT),
                            text("Reproducir").size(14),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center)
                    )
                    .padding([11, 22])
                    .style(theme::hero_cta_button_style)
                    .on_press(Message::PlayHero),
                    button(
                        row![
                            icon(Icon::Plus, 15.0, theme::TEXT_PRIMARY),
                            text("Cola").size(13),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center)
                    )
                    .padding([10, 16])
                    .style(theme::toggle_pill_style(false))
                    .on_press(Message::EnqueueHero),
                    button(icon(Icon::Refresh, 16.0, theme::TEXT_SECONDARY))
                        .padding([10, 12])
                        .style(theme::ghost_icon_button_style)
                        .on_press(Message::CycleHero),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            ]
            .spacing(8)
            .width(Length::Fill);

            let inner: Element<'_, Message> = if stacked {
                column![
                    container(self.cover_element(Some(&key), &hero.album, 160.0, 18.0))
                        .width(Length::Fill)
                        .center_x(Length::Fill),
                    info
                ]
                .spacing(16)
                .into()
            } else {
                row![
                    info,
                    self.cover_element(Some(&key), &hero.album, 192.0, 20.0),
                ]
                .spacing(22)
                .align_y(Alignment::Center)
                .into()
            };

            container(inner)
                .padding(if stacked { [18, 18] } else { [24, 28] })
                .width(Length::Fill)
                .style(theme::hero_card_style)
                .into()
        } else {
            container(text("Escanea tu biblioteca para llenar tu espacio Ainsuca.").size(16))
                .padding(30)
                .width(Length::Fill)
                .style(theme::hero_card_style)
                .into()
        };

        let pick_cols = if stacked { 2 } else { 4 };
        let grid_picks: Vec<&AlbumSummary> = showcase.iter().skip(3).take(4).collect();
        let mut picks_grid = column![].spacing(12);
        for chunk in grid_picks.chunks(pick_cols) {
            let mut r = row![].spacing(12);
            for a in chunk {
                let key = Self::album_cover_key(a);
                r = r.push(
                    button(
                        column![
                            container(self.cover_element(
                                Some(&key),
                                &a.album,
                                if stacked { 132.0 } else { 150.0 },
                                14.0
                            ))
                            .width(Length::Fill)
                            .center_x(Length::Fill),
                            text(truncate(&a.album, 19))
                                .size(13)
                                .color(theme::TEXT_PRIMARY),
                            text(truncate(&a.artist, 20))
                                .size(11)
                                .color(theme::TEXT_SECONDARY),
                        ]
                        .spacing(6)
                        .align_x(Alignment::Start),
                    )
                    .padding(10)
                    .width(Length::FillPortion(1))
                    .style(theme::media_card_button_style)
                    .on_press(Message::OpenAlbum {
                        album: a.album.clone(),
                        artist: a.artist.clone(),
                    }),
                );
            }
            picks_grid = picks_grid.push(r);
        }

        let online_teasers: Element<'_, Message> = if stacked {
            column![
                self.teaser_button(Icon::Radio, theme::ACCENT_CORAL, "Radio en vivo", "Colombia · Radio Browser · SomaFM", Page::Radio),
                self.teaser_button(Icon::Stream, theme::ACCENT_EMERALD, "Streaming abierto", "MusicMP3 · Audius · HearThis · Archive.org", Page::Streaming),
            ]
            .spacing(10)
            .into()
        } else {
            row![
                self.teaser_button(Icon::Radio, theme::ACCENT_CORAL, "Radio en vivo", "Colombia · Radio Browser · SomaFM", Page::Radio),
                self.teaser_button(Icon::Stream, theme::ACCENT_EMERALD, "Streaming abierto", "MusicMP3 · Audius · HearThis · Archive.org", Page::Streaming),
            ]
            .spacing(14)
            .into()
        };

        let body: Element<'_, Message> = if stacked {
            column![
                hero_card,
                online_teasers,
                text("Álbumes recomendados")
                    .size(16)
                    .color(theme::TEXT_PRIMARY),
                picks_grid,
                destacados_card,
                continuar_card,
            ]
            .spacing(14)
            .width(Length::Fill)
            .into()
        } else {
            let left_bento = column![destacados_card, continuar_card]
                .spacing(16)
                .width(Length::Fixed(316.0));
            let right_bento = column![
                hero_card,
                text("Álbumes recomendados de tu archivo")
                    .size(16)
                    .color(theme::TEXT_PRIMARY),
                picks_grid,
                online_teasers,
            ]
            .spacing(14)
            .width(Length::Fill);
            row![left_bento, right_bento]
                .spacing(18)
                .width(Length::Fill)
                .padding([4, 2])
                .into()
        };

        let discover_toggle = row![
            button(
                row![
                    icon(Icon::Sparkles, 13.0, theme::accent_light()),
                    text(if self.show_discovery {
                        "Ocultar sugerencias de streaming"
                    } else {
                        "Sugerencias desde streaming"
                    })
                    .size(theme::fs(12.0)),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([6, 12])
            .style(theme::toggle_pill_style(self.show_discovery))
            .on_press(Message::ToggleDiscovery),
        ];

        let mut home_col = column![body, discover_toggle].spacing(12).width(Length::Fill);
        if self.show_discovery {
            home_col = home_col.push(self.view_discovery_panel());
        }

        scrollable(home_col)
            .style(theme::clean_scrollable_style)
            .height(Length::Fill)
            .into()
    }

    fn teaser_button(
        &self,
        ic: Icon,
        color: iced::Color,
        title: &'static str,
        subtitle: &'static str,
        target: Page,
    ) -> Element<'_, Message> {
        button(
            row![
                container(icon(ic, 20.0, color))
                    .padding(11)
                    .style(theme::pill_container_style(color)),
                column![
                    text(title).size(14).color(theme::TEXT_PRIMARY),
                    text(subtitle).size(11).color(theme::TEXT_SECONDARY),
                ]
                .spacing(2),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        )
        .padding(12)
        .width(Length::FillPortion(1))
        .style(theme::media_card_button_style)
        .on_press(Message::Navigate(target))
        .into()
    }

    fn view_albums(&self, cols: usize, is_mobile: bool) -> Element<'_, Message> {
        if let Some((album, tracks)) = &self.selected_album {
            let key = Self::album_cover_key(album);
            let back = button(
                row![
                    icon(Icon::ArrowLeft, 15.0, theme::TEXT_PRIMARY),
                    text("Volver a álbumes").size(13),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([8, 14])
            .style(theme::toggle_pill_style(false))
            .on_press(Message::CloseAlbum);

            let meta_col = column![
                container(
                    text(album.format.to_uppercase())
                        .size(10)
                        .color(theme::accent_light())
                )
                .padding([3, 9])
                .style(theme::pill_container_style(theme::accent())),
                text(&album.album)
                    .size(if is_mobile { 22 } else { 28 })
                    .color(theme::TEXT_PRIMARY),
                text(&album.artist).size(15).color(theme::TEXT_SECONDARY),
                text(format!(
                    "{}{} · {}",
                    album.year.map(|y| format!("{y} · ")).unwrap_or_default(),
                    track_count_label(album.track_count),
                    format_hours(album.duration_ms)
                ))
                .size(12)
                .color(theme::TEXT_MUTED),
                space::vertical().height(6),
                row![
                    button(
                        row![
                            icon(Icon::Play, 14.0, theme::INK_ON_LIGHT),
                            text("Reproducir").size(13),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center)
                    )
                    .padding([10, 20])
                    .style(theme::hero_cta_button_style)
                    .on_press(Message::PlayAlbum),
                    button(
                        row![
                            icon(Icon::Plus, 14.0, theme::TEXT_PRIMARY),
                            text("Cola").size(13),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center)
                    )
                    .padding([10, 16])
                    .style(theme::toggle_pill_style(false))
                    .on_press(Message::EnqueueAlbum),
                ]
                .spacing(10),
            ]
            .spacing(6);

            let hero_inner: Element<'_, Message> = if is_mobile {
                column![
                    self.cover_element(Some(&key), &album.album, 150.0, 16.0),
                    meta_col
                ]
                .spacing(14)
                .align_x(Alignment::Center)
                .into()
            } else {
                row![
                    self.cover_element(Some(&key), &album.album, 172.0, 18.0),
                    meta_col
                ]
                .spacing(22)
                .align_y(Alignment::Center)
                .into()
            };

            let hero = container(hero_inner)
                .padding(18)
                .width(Length::Fill)
                .style(theme::hero_card_style);

            let current_path = self.queue.current().map(|t| t.path.as_str());
            let mut list = column![].spacing(4);
            for (i, t) in tracks.iter().enumerate() {
                let playing = current_path == Some(t.path.as_str());
                list = list.push(
                    row![
                        button(
                            row![
                                text(format!("{:>2}", t.track_number.unwrap_or((i + 1) as u32)))
                                    .size(12)
                                    .width(26)
                                    .color(if playing {
                                        theme::accent_light()
                                    } else {
                                        theme::TEXT_MUTED
                                    }),
                                text(truncate(&t.title, if is_mobile { 24 } else { 52 }))
                                    .size(14)
                                    .width(Length::Fill),
                                text(format_ms(t.duration_ms))
                                    .size(12)
                                    .width(44)
                                    .color(theme::TEXT_SECONDARY),
                            ]
                            .spacing(8)
                            .align_y(Alignment::Center),
                        )
                        .padding([10, 12])
                        .width(Length::Fill)
                        .style(theme::row_button_style(playing))
                        .on_press(Message::PlayTrack(t.clone())),
                        button(icon(Icon::ListPlus, 15.0, theme::TEXT_SECONDARY))
                            .padding(8)
                            .style(theme::ghost_icon_button_style)
                            .on_press(Message::OpenPlaylistPicker(t.clone())),
                        button(icon(Icon::Plus, 15.0, theme::TEXT_SECONDARY))
                            .padding(8)
                            .style(theme::ghost_icon_button_style)
                            .on_press(Message::EnqueueTrack(t.clone())),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                );
            }

            return scrollable(column![back, hero, list].spacing(14))
                .style(theme::clean_scrollable_style)
                .height(Length::Fill)
                .into();
        }

        let shown = self.albums_visible.min(self.albums.len());
        let visible = &self.albums[..shown];

        let mut filters_row = row![].spacing(6).align_y(Alignment::Center);
        for f in AlbumFilter::ALL {
            filters_row = filters_row.push(
                button(text(f.label()).size(theme::fs(11.0)))
                    .padding([5, 10])
                    .style(theme::filter_pill_style(self.album_filter == f))
                    .on_press(Message::SetAlbumFilter(f)),
            );
        }
        filters_row = filters_row.push(space::horizontal().width(8));
        for s in AlbumSort::ALL {
            filters_row = filters_row.push(
                button(text(s.label()).size(theme::fs(11.0)))
                    .padding([5, 10])
                    .style(theme::toggle_pill_style(self.album_sort == s))
                    .on_press(Message::SetAlbumSort(s)),
            );
        }
        let filters_bar = scrollable(filters_row).direction(scrollable::Direction::Horizontal(
            scrollable::Scrollbar::hidden(),
        ));

        let header = row![
            text(format!("Álbumes · {}", self.albums.len()))
                .size(theme::fs(if is_mobile { 18.0 } else { 22.0 }))
                .color(theme::TEXT_PRIMARY),
            space::horizontal().width(Length::Fill),
            button(
                row![
                    icon(Icon::Sparkles, 13.0, theme::accent_light()),
                    text("Descubrir").size(theme::fs(11.0)),
                ]
                .spacing(4)
                .align_y(Alignment::Center),
            )
            .padding([5, 10])
            .style(theme::toggle_pill_style(self.show_discovery))
            .on_press(Message::ToggleDiscovery),
            text(if shown < self.albums.len() {
                format!("{shown} / {}", self.albums.len())
            } else {
                format!("Todos ({})", self.albums.len())
            })
            .size(12)
            .color(theme::TEXT_MUTED),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        if visible.is_empty() {
            return column![
                header,
                filters_bar,
                container(
                    text("No hay álbumes que coincidan con tus filtros.")
                        .size(15)
                        .color(theme::TEXT_MUTED)
                )
                .padding(40)
            ]
            .spacing(10)
            .into();
        }

        let img_sz = match cols {
            1 => 220.0,
            2 => 148.0,
            3 => 176.0,
            _ => 204.0,
        };
        let mut grid = column![].spacing(12);
        for chunk in visible.chunks(cols) {
            let mut r = row![].spacing(12);
            for a in chunk {
                let key = Self::album_cover_key(a);
                let card = button(
                    column![
                        container(self.cover_element(Some(&key), &a.album, img_sz, 14.0))
                            .width(Length::Fill)
                            .center_x(Length::Fill),
                        text(truncate(&a.album, 22))
                            .size(13)
                            .color(theme::TEXT_PRIMARY),
                        text(truncate(&a.artist, 24))
                            .size(11)
                            .color(theme::TEXT_SECONDARY),
                        text(format!(
                            "{} · {}",
                            track_count_label(a.track_count),
                            a.format.to_uppercase()
                        ))
                        .size(10)
                        .color(theme::TEXT_MUTED),
                    ]
                    .spacing(4),
                )
                .padding(10)
                .width(Length::FillPortion(1))
                .style(theme::media_card_button_style)
                .on_press(Message::OpenAlbum {
                    album: a.album.clone(),
                    artist: a.artist.clone(),
                });
                r = r.push(card);
            }
            for _ in chunk.len()..cols {
                r = r.push(space::horizontal().width(Length::FillPortion(1)));
            }
            grid = grid.push(r);
        }

        if shown < self.albums.len() {
            grid = grid.push(
                container(
                    text(format!(
                        "Mostrando {shown} de {} álbumes — desliza para cargar más…",
                        self.albums.len()
                    ))
                    .size(12)
                    .color(theme::TEXT_MUTED),
                )
                .width(Length::Fill)
                .center_x(Length::Fill)
                .padding(16),
            );
        }

        let mut root = column![header, filters_bar]
            .spacing(10)
            .height(Length::Fill);
        if self.show_discovery {
            root = root.push(self.view_discovery_panel());
        }
        root.push(
            scrollable(grid)
                .on_scroll(Message::AlbumsScrolled)
                .style(theme::clean_scrollable_style)
                .height(Length::Fill),
        )
        .into()
    }

    fn view_tracks(&self, is_mobile: bool) -> Element<'_, Message> {
        let shown = self.tracks_visible.min(self.tracks.len());
        let mut t_filters = row![].spacing(6).align_y(Alignment::Center);
        for f in TrackFilter::ALL {
            t_filters = t_filters.push(
                button(text(f.label()).size(theme::fs(11.0)))
                    .padding([5, 10])
                    .style(theme::filter_pill_style(self.track_filter == f))
                    .on_press(Message::SetTrackFilter(f)),
            );
        }
        t_filters = t_filters.push(space::horizontal().width(8));
        for s in TrackSort::ALL {
            t_filters = t_filters.push(
                button(text(s.label()).size(theme::fs(11.0)))
                    .padding([5, 10])
                    .style(theme::toggle_pill_style(self.track_sort == s))
                    .on_press(Message::SetTrackSort(s)),
            );
        }
        let filters_bar = scrollable(t_filters).direction(scrollable::Direction::Horizontal(
            scrollable::Scrollbar::hidden(),
        ));

        let header = row![
            text(format!("Canciones · {}", self.tracks.len()))
                .size(theme::fs(if is_mobile { 18.0 } else { 22.0 }))
                .color(theme::TEXT_PRIMARY),
            space::horizontal().width(Length::Fill),
            button(
                row![
                    icon(Icon::Sparkles, 13.0, theme::accent_light()),
                    text("Descubrir").size(theme::fs(11.0)),
                ]
                .spacing(4)
                .align_y(Alignment::Center),
            )
            .padding([5, 10])
            .style(theme::toggle_pill_style(self.show_discovery))
            .on_press(Message::ToggleDiscovery),
            text(if shown < self.tracks.len() {
                format!("{shown} / {}", self.tracks.len())
            } else {
                format!("Todas ({})", self.tracks.len())
            })
            .size(12)
            .color(theme::TEXT_MUTED),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        let current_path = self.queue.current().map(|t| t.path.as_str());
        let mut list = column![].spacing(3);
        for (idx, t) in self.tracks[..shown].iter().enumerate() {
            let playing = current_path == Some(t.path.as_str());
            let fmt_color = if t.format == "flac" {
                theme::ACCENT_EMERALD
            } else {
                theme::TEXT_MUTED
            };
            list = list.push(
                row![
                    button(
                        row![
                            icon(
                                if playing { Icon::Play } else { Icon::Disc },
                                14.0,
                                if playing {
                                    theme::accent_light()
                                } else {
                                    theme::TEXT_MUTED
                                }
                            ),
                            column![
                                text(truncate(&t.title, if is_mobile { 24 } else { 44 })).size(14),
                                text(format!(
                                    "{} · {}",
                                    truncate(&t.artist, if is_mobile { 18 } else { 28 }),
                                    truncate(&t.album, if is_mobile { 14 } else { 28 })
                                ))
                                .size(11)
                                .color(theme::TEXT_SECONDARY),
                            ]
                            .width(Length::Fill)
                            .spacing(1),
                            if is_mobile {
                                Element::from(space::horizontal().width(0))
                            } else {
                                container(text(t.format.to_uppercase()).size(10).color(fmt_color))
                                    .padding([2, 8])
                                    .style(theme::pill_container_style(fmt_color))
                                    .into()
                            },
                            text(format_ms(t.duration_ms))
                                .size(12)
                                .width(44)
                                .color(theme::TEXT_SECONDARY),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    )
                    .padding([8, 10])
                    .width(Length::Fill)
                    .style(theme::row_button_style(playing))
                    .on_press(Message::PlayTrackFromList(idx)),
                    if is_mobile {
                        Element::from(space::horizontal().width(0))
                    } else {
                        button(icon(Icon::PlayNext, 15.0, theme::TEXT_SECONDARY))
                            .padding(7)
                            .style(theme::ghost_icon_button_style)
                            .on_press(Message::PlayNextTrack(t.clone()))
                            .into()
                    },
                    button(icon(Icon::ListPlus, 15.0, theme::TEXT_SECONDARY))
                        .padding(7)
                        .style(theme::ghost_icon_button_style)
                        .on_press(Message::OpenPlaylistPicker(t.clone())),
                    button(icon(Icon::Plus, 15.0, theme::TEXT_SECONDARY))
                        .padding(7)
                        .style(theme::ghost_icon_button_style)
                        .on_press(Message::EnqueueTrack(t.clone())),
                ]
                .spacing(2)
                .align_y(Alignment::Center),
            );
        }

        if shown < self.tracks.len() {
            list = list.push(
                container(
                    text(format!(
                        "Mostrando {shown} de {} canciones — desliza para cargar más…",
                        self.tracks.len()
                    ))
                    .size(12)
                    .color(theme::TEXT_MUTED),
                )
                .width(Length::Fill)
                .center_x(Length::Fill)
                .padding(16),
            );
        }

        let mut root = column![header, filters_bar]
            .spacing(10)
            .height(Length::Fill);
        if self.show_discovery {
            root = root.push(self.view_discovery_panel());
        }
        root.push(
            scrollable(list)
                .on_scroll(Message::TracksScrolled)
                .style(theme::clean_scrollable_style)
                .height(Length::Fill),
        )
        .into()
    }

    fn view_artists(&self, is_mobile: bool) -> Element<'_, Message> {
        let mut sort_row = row![].spacing(4);
        for s in ArtistSort::ALL {
            sort_row = sort_row.push(
                button(text(s.label()).size(theme::fs(10.5)))
                    .padding([4, 8])
                    .style(theme::toggle_pill_style(self.artist_sort == s))
                    .on_press(Message::SetArtistSort(s)),
            );
        }
        let mut left_list = column![
            scrollable(sort_row).direction(scrollable::Direction::Horizontal(
                scrollable::Scrollbar::hidden(),
            )),
        ]
        .spacing(4);
        for a in &self.artists {
            let active = self.selected_artist.as_deref() == Some(a.artist.as_str());
            left_list = left_list.push(
                button(
                    row![
                        text(truncate(&a.artist, 22)).size(13).width(Length::Fill),
                        text(format!("{}", a.track_count))
                            .size(11)
                            .color(theme::TEXT_MUTED),
                    ]
                    .align_y(Alignment::Center),
                )
                .padding([8, 10])
                .width(Length::Fill)
                .style(theme::row_button_style(active))
                .on_press(Message::SelectArtist(a.artist.clone())),
            );
        }

        let right_header = row![
            text(
                self.selected_artist
                    .clone()
                    .unwrap_or_else(|| "Selecciona un artista".into())
            )
            .size(if is_mobile { 18 } else { 22 })
            .color(theme::TEXT_PRIMARY),
            space::horizontal().width(Length::Fill),
            button(
                row![
                    icon(Icon::Play, 14.0, theme::INK_ON_LIGHT),
                    text("Todo").size(13),
                ]
                .spacing(6)
                .align_y(Alignment::Center)
            )
            .padding([8, 16])
            .style(theme::hero_cta_button_style)
            .on_press(Message::PlayArtistAll),
        ]
        .align_y(Alignment::Center);

        let current_path = self.queue.current().map(|t| t.path.as_str());
        let mut right_list = column![].spacing(4);
        for t in &self.artist_tracks {
            let playing = current_path == Some(t.path.as_str());
            right_list = right_list.push(
                button(
                    row![
                        icon(
                            if playing { Icon::Play } else { Icon::Tracks },
                            14.0,
                            if playing {
                                theme::accent_light()
                            } else {
                                theme::TEXT_MUTED
                            }
                        ),
                        column![
                            text(truncate(&t.title, 36)).size(14),
                            text(truncate(&t.album, 30))
                                .size(11)
                                .color(theme::TEXT_MUTED),
                        ]
                        .width(Length::Fill),
                        text(format_ms(t.duration_ms))
                            .size(12)
                            .color(theme::TEXT_SECONDARY),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                )
                .padding([8, 12])
                .width(Length::Fill)
                .style(theme::row_button_style(playing))
                .on_press(Message::PlayTrack(t.clone())),
            );
        }

        if is_mobile {
            column![
                container(
                    scrollable(left_list)
                        .style(theme::clean_scrollable_style)
                        .height(170)
                )
                .width(Length::Fill)
                .padding(6)
                .style(theme::bento_card_style),
                right_header,
                scrollable(right_list)
                    .style(theme::clean_scrollable_style)
                    .height(Length::Fill),
            ]
            .spacing(10)
            .height(Length::Fill)
            .into()
        } else {
            row![
                container(
                    scrollable(left_list)
                        .style(theme::clean_scrollable_style)
                        .height(Length::Fill)
                )
                .width(248)
                .height(Length::Fill)
                .padding(8)
                .style(theme::bento_card_style),
                column![
                    right_header,
                    scrollable(right_list)
                        .style(theme::clean_scrollable_style)
                        .height(Length::Fill),
                ]
                .spacing(12)
                .width(Length::Fill)
                .height(Length::Fill),
            ]
            .spacing(16)
            .height(Length::Fill)
            .into()
        }
    }

    fn view_radio(&self, cols: usize, is_mobile: bool) -> Element<'_, Message> {
        let cats_row: Element<'_, Message> = {
            let slice = if is_mobile {
                &RADIO_CATEGORIES[..]
            } else {
                &RADIO_CATEGORIES[6..]
            };
            let mut r = row![].spacing(6);
            for &(cat, label) in slice {
                r = r.push(
                    button(text(label).size(11))
                        .padding([6, 11])
                        .style(theme::toggle_pill_style(self.radio_category == cat))
                        .on_press(Message::SelectRadioCategory(cat)),
                );
            }
            if is_mobile {
                scrollable(r)
                    .direction(scrollable::Direction::Horizontal(
                        scrollable::Scrollbar::hidden(),
                    ))
                    .into()
            } else {
                r.into()
            }
        };

        let mut r_sort = row![].spacing(6).align_y(Alignment::Center);
        for s in RadioSort::ALL {
            r_sort = r_sort.push(
                button(text(s.label()).size(theme::fs(11.0)))
                    .padding([5, 10])
                    .style(theme::filter_pill_style(self.radio_sort == s))
                    .on_press(Message::SetRadioSort(s)),
            );
        }

        let reload_btn = button(
            row![
                icon(Icon::Refresh, 14.0, theme::TEXT_PRIMARY),
                text("Recargar").size(12),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .padding([7, 12])
        .style(theme::toggle_pill_style(false))
        .on_press(Message::ReloadRadio);

        let r_sort_scroll = scrollable(r_sort).direction(scrollable::Direction::Horizontal(
            scrollable::Scrollbar::hidden(),
        ));

        let header: Element<'_, Message> = if is_mobile {
            column![
                row![
                    column![
                        text("Radio en vivo")
                            .size(theme::fs(18.0))
                            .color(theme::TEXT_PRIMARY),
                        text("Radio Browser API & SomaFM")
                            .size(11.5)
                            .color(theme::TEXT_SECONDARY),
                    ]
                    .spacing(2)
                    .width(Length::Fill),
                    reload_btn,
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                r_sort_scroll,
            ]
            .spacing(8)
            .into()
        } else {
            row![
                column![
                    text("Radio en vivo")
                        .size(theme::fs(22.0))
                        .color(theme::TEXT_PRIMARY),
                    text("Radio Browser API & SomaFM")
                        .size(12)
                        .color(theme::TEXT_SECONDARY),
                ]
                .spacing(2),
                space::horizontal().width(Length::Fill),
                r_sort_scroll,
                reload_btn,
            ]
            .spacing(10)
            .align_y(Alignment::Center)
            .into()
        };

        let body: Element<'_, Message> = if self.radio_loading {
            container(
                text("Sintonizando emisoras…")
                    .size(15)
                    .color(theme::accent_light()),
            )
            .padding(32)
            .into()
        } else if let Some(ref err) = self.radio_error {
            container(
                column![
                    text(format!("Error cargando emisoras: {err}"))
                        .size(13)
                        .color(theme::ACCENT_CORAL),
                    button(text("Reintentar").size(12))
                        .padding([7, 14])
                        .style(theme::hero_cta_button_style)
                        .on_press(Message::ReloadRadio),
                ]
                .spacing(10),
            )
            .padding(20)
            .style(theme::bento_card_style)
            .into()
        } else {
            let mut grid = column![].spacing(12);
            for chunk in self.radio_stations.chunks(cols) {
                let mut r = row![].spacing(12);
                for st in chunk {
                    let key = format!("rad:{}", st.id);
                    let playing = self
                        .now_playing
                        .as_ref()
                        .and_then(|n| n.cover_key.as_deref())
                        == Some(key.as_str())
                        || self.snap.current_path.as_deref() == Some(Path::new(&st.stream_url));
                    let card = button(
                        row![
                            self.cover_element(
                                st.artwork_url.as_ref().map(|_| key.as_str()),
                                &st.name,
                                58.0,
                                12.0,
                            ),
                            column![
                                text(truncate(&st.name, 26))
                                    .size(13)
                                    .color(if playing {
                                        theme::accent_light()
                                    } else {
                                        theme::TEXT_PRIMARY
                                    }),
                                text(truncate(&st.tags, 30))
                                    .size(11)
                                    .color(theme::TEXT_SECONDARY),
                                row![
                                    container(
                                        text("EN VIVO").size(9).color(theme::ACCENT_CORAL)
                                    )
                                    .padding([2, 7])
                                    .style(theme::pill_container_style(theme::ACCENT_CORAL)),
                                    text(format!(
                                        "{} · {} {}k",
                                        st.country, st.codec, st.bitrate_kbps
                                    ))
                                    .size(10)
                                    .color(theme::TEXT_MUTED),
                                ]
                                .spacing(6)
                                .align_y(Alignment::Center),
                            ]
                            .spacing(4)
                            .width(Length::Fill),
                        ]
                        .spacing(12)
                        .align_y(Alignment::Center),
                    )
                    .padding(12)
                    .width(Length::FillPortion(1))
                    .style(theme::media_card_button_style)
                    .on_press(Message::PlayRadio(st.clone()));
                    r = r.push(card);
                }
                for _ in chunk.len()..cols {
                    r = r.push(space::horizontal().width(Length::FillPortion(1)));
                }
                grid = grid.push(r);
            }
            scrollable(grid)
                .style(theme::clean_scrollable_style)
                .height(Length::Fill)
                .into()
        };

        column![header, cats_row, body]
            .spacing(12)
            .height(Length::Fill)
            .into()
    }

    fn view_stream_card_grid(
        &self,
        items: &[&StreamingItem],
        cols: usize,
        img_sz: f32,
    ) -> Element<'_, Message> {
        let mut g = column![].spacing(12);
        for chunk in items.chunks(cols) {
            let mut r = row![].spacing(12);
            for it in chunk {
                let key = format!("str:{}", it.id);
                let cat = classify_streaming_item(it);
                let badge_color = match cat {
                    ReleaseCategory::StudioAlbum => theme::ACCENT_EMERALD,
                    ReleaseCategory::SingleEp => theme::accent_light(),
                    ReleaseCategory::Compilation => theme::TEXT_SECONDARY,
                    ReleaseCategory::Live | ReleaseCategory::Remix => theme::ACCENT_CORAL,
                    ReleaseCategory::Track => theme::accent(),
                };
                let badge_txt = match cat {
                    ReleaseCategory::StudioAlbum => "ÁLBUM",
                    ReleaseCategory::SingleEp => "SENCILLO / EP",
                    ReleaseCategory::Compilation => "COMPILACIÓN",
                    ReleaseCategory::Live => "EN VIVO",
                    ReleaseCategory::Remix => "REMIX",
                    ReleaseCategory::Track => "CANCIÓN",
                };
                let is_sel = self.selected_stream_ids.contains(&it.id);
                let dl_btn: Element<'_, Message> =
                    if it.stream_url.is_some() || it.kind == StreamingKind::Album {
                        button(icon(Icon::Download, 14.0, theme::TEXT_SECONDARY))
                            .padding(5)
                            .style(theme::ghost_icon_button_style)
                            .on_press(Message::OpenDownloadModal((*it).clone()))
                            .into()
                    } else {
                        space::horizontal().width(0).into()
                    };
                let press_msg = if self.stream_select_mode {
                    Message::ToggleSelectStreamItem(it.id.clone())
                } else {
                    Message::OpenStreamingItem((*it).clone())
                };
                let sel_indicator: Element<'_, Message> = if self.stream_select_mode {
                    text(if is_sel { "☑" } else { "☐" })
                        .size(13)
                        .color(if is_sel {
                            theme::accent_light()
                        } else {
                            theme::TEXT_MUTED
                        })
                        .into()
                } else {
                    space::horizontal().width(0).into()
                };
                let year_meta = extract_item_year(it)
                    .map(|y| format!("{y}"))
                    .or_else(|| it.duration_ms.map(format_ms))
                    .unwrap_or_else(|| truncate(&it.meta, 14));
                let card = button(
                    column![
                        container(self.cover_element(
                            it.artwork_url.as_ref().map(|_| key.as_str()),
                            &it.title,
                            img_sz,
                            14.0,
                        ))
                        .width(Length::Fill)
                        .center_x(Length::Fill),
                        row![
                            sel_indicator,
                            text(truncate(&it.title, 22))
                                .size(theme::fs(13.0))
                                .color(theme::TEXT_PRIMARY)
                                .width(Length::Fill),
                        ]
                        .spacing(4)
                        .align_y(Alignment::Center),
                        text(truncate(&it.artist, 22))
                            .size(theme::fs(11.0))
                            .color(theme::TEXT_SECONDARY),
                        row![
                            container(text(badge_txt).size(9).color(badge_color))
                                .padding([2, 7])
                                .style(theme::pill_container_style(badge_color)),
                            text(year_meta)
                                .size(10)
                                .color(theme::TEXT_MUTED)
                                .width(Length::Fill),
                            dl_btn,
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                    ]
                    .spacing(5),
                )
                .padding(10)
                .width(Length::FillPortion(1))
                .style(move |t, st| {
                    if is_sel {
                        (theme::row_button_style(true))(t, st)
                    } else {
                        theme::media_card_button_style(t, st)
                    }
                })
                .on_press(press_msg);
                r = r.push(card);
            }
            for _ in chunk.len()..cols {
                r = r.push(space::horizontal().width(Length::FillPortion(1)));
            }
            g = g.push(r);
        }
        g.into()
    }

    fn view_streaming(&self, cols: usize, is_mobile: bool) -> Element<'_, Message> {
        if let Some((album, tracks)) = &self.selected_remote_album {
            let dl_album_btn = button(
                row![
                    icon(Icon::Download, 14.0, theme::INK_ON_LIGHT),
                    text(format!("Descargar álbum ({})", tracks.len()))
                        .size(12)
                        .color(theme::INK_ON_LIGHT),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([8, 14])
            .style(theme::hero_cta_button_style)
            .on_press(Message::OpenBatchDownloadModal(tracks.clone()));

            let back = row![
                button(
                    row![
                        icon(Icon::ArrowLeft, 15.0, theme::TEXT_PRIMARY),
                        text(format!("Volver a {}", album.source)).size(13),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .padding([8, 14])
                .style(theme::toggle_pill_style(false))
                .on_press(Message::CloseRemoteAlbum),
                space::horizontal().width(Length::Fill),
                button(text(if self.stream_select_mode { "Salir selección" } else { "Seleccionar" }).size(12))
                    .padding([7, 12])
                    .style(theme::toggle_pill_style(self.stream_select_mode))
                    .on_press(Message::ToggleStreamSelectMode),
                dl_album_btn,
            ]
            .spacing(8)
            .align_y(Alignment::Center);

            let key = format!("str:{}", album.id);
            let hero = container(
                row![
                    self.cover_element(
                        album.artwork_url.as_ref().map(|_| key.as_str()),
                        &album.title,
                        if is_mobile { 96.0 } else { 140.0 },
                        16.0,
                    ),
                    column![
                        text(format!("{} · {}", album.source.to_uppercase(), truncate(&album.meta, 24)))
                            .size(10)
                            .color(theme::ACCENT_EMERALD),
                        text(&album.title)
                            .size(if is_mobile { 18 } else { 24 })
                            .color(theme::TEXT_PRIMARY),
                        text(&album.artist).size(14).color(theme::TEXT_SECONDARY),
                        text(format!("{} canciones MP3", tracks.len()))
                            .size(12)
                            .color(theme::TEXT_MUTED),
                    ]
                    .spacing(5),
                ]
                .spacing(16)
                .align_y(Alignment::Center),
            )
            .padding(16)
            .width(Length::Fill)
            .style(theme::hero_card_style);

            let sel_bar: Element<'_, Message> = if self.stream_select_mode {
                let sel_n = tracks
                    .iter()
                    .filter(|t| self.selected_stream_ids.contains(&t.id))
                    .count();
                row![
                    button(text("Seleccionar todo").size(11.5))
                        .padding([6, 10])
                        .style(theme::toggle_pill_style(false))
                        .on_press(Message::SelectAllVisibleStreamItems),
                    button(text("Limpiar").size(11.5))
                        .padding([6, 10])
                        .style(theme::toggle_pill_style(false))
                        .on_press(Message::ClearStreamSelection),
                    space::horizontal().width(Length::Fill),
                    button(text(format!("Descargar seleccionadas ({sel_n})")).size(11.5).color(theme::INK_ON_LIGHT))
                        .padding([6, 12])
                        .style(theme::hero_cta_button_style)
                        .on_press(Message::DownloadSelectedStreamItems),
                ]
                .spacing(6)
                .align_y(Alignment::Center)
                .into()
            } else {
                space::vertical().height(0).into()
            };

            let mut list = column![].spacing(4);
            for (i, t) in tracks.iter().enumerate() {
                let is_sel = self.selected_stream_ids.contains(&t.id);
                let row_msg = if self.stream_select_mode {
                    Message::ToggleSelectStreamItem(t.id.clone())
                } else {
                    Message::PlayRemoteTrackInList {
                        tracks: tracks.clone(),
                        index: i,
                    }
                };
                let prefix = if self.stream_select_mode {
                    if is_sel { "☑" } else { "☐" }.to_string()
                } else {
                    format!("{:>2}", i + 1)
                };
                list = list.push(
                    row![
                        button(
                            row![
                                text(prefix)
                                    .size(12)
                                    .width(26)
                                    .color(if is_sel { theme::accent_light() } else { theme::TEXT_MUTED }),
                                text(truncate(&t.title, if is_mobile { 22 } else { 48 }))
                                    .size(14)
                                    .width(Length::Fill),
                                text(t.duration_ms.map(format_ms).unwrap_or_else(|| "MP3".into()))
                                    .size(12)
                                    .color(theme::TEXT_SECONDARY),
                            ]
                            .spacing(8)
                            .align_y(Alignment::Center),
                        )
                        .padding([10, 12])
                        .width(Length::Fill)
                        .style(theme::row_button_style(is_sel))
                        .on_press(row_msg),
                        button(icon(Icon::Download, 15.0, theme::TEXT_SECONDARY))
                            .padding(8)
                            .style(theme::ghost_icon_button_style)
                            .on_press(Message::OpenDownloadModal(t.clone())),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                );
            }
            return scrollable(column![back, hero, sel_bar, list].spacing(12))
                .style(theme::clean_scrollable_style)
                .height(Length::Fill)
                .into();
        }

        let source_row: Element<'_, Message> = if is_mobile {
            let mut r = row![
                button(text("Explorar").size(12))
                    .padding([6, 12])
                    .style(theme::filter_pill_style(self.extra_stream_mode == 1))
                    .on_press(Message::OpenCatalogExplore),
                button(text("MusicMP3").size(12))
                    .padding([6, 12])
                    .style(theme::filter_pill_style(
                        self.extra_stream_mode == 0
                            && self.streaming_source == StreamingSource::MusicMp3
                    ))
                    .on_press(Message::SelectStreamingSource(StreamingSource::MusicMp3)),
                button(text("Comunidad").size(12))
                    .padding([6, 12])
                    .style(theme::filter_pill_style(self.extra_stream_mode == 2))
                    .on_press(Message::OpenSoundCloudMode),
                button(text("Audius").size(12))
                    .padding([6, 12])
                    .style(theme::filter_pill_style(
                        self.extra_stream_mode == 0
                            && self.streaming_source == StreamingSource::Audius
                    ))
                    .on_press(Message::SelectStreamingSource(StreamingSource::Audius)),
                button(text("HearThis").size(12))
                    .padding([6, 12])
                    .style(theme::filter_pill_style(
                        self.extra_stream_mode == 0
                            && self.streaming_source == StreamingSource::HearThis
                    ))
                    .on_press(Message::SelectStreamingSource(StreamingSource::HearThis)),
                button(text("Archive.org").size(12))
                    .padding([6, 12])
                    .style(theme::filter_pill_style(
                        self.extra_stream_mode == 0
                            && self.streaming_source == StreamingSource::Archive
                    ))
                    .on_press(Message::SelectStreamingSource(StreamingSource::Archive)),
            ]
            .spacing(6);
            if is_plugin_active("yt-dlp") {
                r = r.push(
                    button(text("Externo").size(12))
                        .padding([6, 12])
                        .style(theme::filter_pill_style(self.extra_stream_mode == 3))
                        .on_press(Message::OpenYtMusicMode),
                );
            }
            scrollable(r)
                .direction(scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::hidden(),
                ))
                .into()
        } else {
            row![].into()
        };

        let sub_filters: Element<'_, Message> = if self.extra_stream_mode == 2 {
            text("Audio comunitario — pistas, sets y mezclas independientes")
                .size(12)
                .color(theme::TEXT_MUTED)
                .into()
        } else if self.extra_stream_mode == 3 {
            text("Extractor externo opcional (plugin yt-dlp)")
                .size(12)
                .color(theme::TEXT_MUTED)
                .into()
        } else {
            match self.streaming_source {
            StreamingSource::MusicMp3 => {
                let mut r = row![
                    button(text("Sin filtro").size(11))
                        .padding([6, 11])
                        .style(theme::toggle_pill_style(self.musicmp3_cat.is_none()))
                        .on_press(Message::SelectMusicMp3Category(None)),
                ]
                .spacing(6);
                for c in MUSICMP3_CATEGORIES {
                    r = r.push(
                        button(text(c.label()).size(11))
                            .padding([6, 11])
                            .style(theme::toggle_pill_style(self.musicmp3_cat == Some(c)))
                            .on_press(Message::SelectMusicMp3Category(Some(c))),
                    );
                }
                if !self.streaming_query.trim().is_empty() {
                    r = r.push(
                        text("· Búsqueda global sin filtro")
                            .size(11)
                            .color(theme::accent_light()),
                    );
                }
                scrollable(r)
                    .direction(scrollable::Direction::Horizontal(
                        scrollable::Scrollbar::hidden(),
                    ))
                    .into()
            }
            StreamingSource::Audius => {
                let mut r = row![].spacing(6);
                for g in AUDIUS_GENRES {
                    r = r.push(
                        button(text(g.label()).size(11))
                            .padding([6, 11])
                            .style(theme::toggle_pill_style(self.audius_genre == g))
                            .on_press(Message::SelectAudiusGenre(g)),
                    );
                }
                scrollable(r)
                    .direction(scrollable::Direction::Horizontal(
                        scrollable::Scrollbar::hidden(),
                    ))
                    .into()
            }
            StreamingSource::Archive => {
                let mut r = row![].spacing(6);
                for c in ARCHIVE_CATS {
                    r = r.push(
                        button(text(c.label()).size(11))
                            .padding([6, 11])
                            .style(theme::toggle_pill_style(self.archive_cat == c))
                            .on_press(Message::SelectArchiveCategory(c)),
                    );
                }
                scrollable(r)
                    .direction(scrollable::Direction::Horizontal(
                        scrollable::Scrollbar::hidden(),
                    ))
                    .into()
            }
            StreamingSource::HearThis => text("Sets, mezclas y música independiente popular")
                .size(12)
                .color(theme::TEXT_MUTED)
                .into(),
            }
        };

        let header = row![
            column![
                text("Streaming")
                    .size(if is_mobile { 18 } else { 22 })
                    .color(theme::TEXT_PRIMARY),
                text("Explorar · MusicMP3 ★ · Comunidad · Audius · HearThis · Archive")
                    .size(12)
                    .color(theme::TEXT_SECONDARY),
            ]
            .spacing(2),
            space::horizontal().width(Length::Fill),
            button(
                row![
                    icon(Icon::Refresh, 14.0, theme::TEXT_PRIMARY),
                    text("Recargar").size(12),
                ]
                .spacing(6)
                .align_y(Alignment::Center)
            )
            .padding([7, 12])
            .style(theme::toggle_pill_style(false))
            .on_press(Message::ReloadStreaming),
        ]
        .align_y(Alignment::Center);

        if self.extra_stream_mode == 1 {
            return column![
                header,
                source_row,
                scrollable(self.view_catalog_explore(is_mobile))
                    .style(theme::clean_scrollable_style)
                    .height(Length::Fill),
            ]
            .spacing(10)
            .height(Length::Fill)
            .into();
        }

        let body: Element<'_, Message> = if self.streaming_loading || self.remote_album_loading {
            container(
                text("Cargando catálogo de streaming…")
                    .size(15)
                    .color(theme::ACCENT_EMERALD),
            )
            .padding(32)
            .into()
        } else if let Some(ref err) = self.streaming_error {
            container(
                column![
                    text(format!("Error cargando streaming: {err}"))
                        .size(13)
                        .color(theme::ACCENT_CORAL),
                    button(text("Reintentar").size(12))
                        .padding([7, 14])
                        .style(theme::hero_cta_button_style)
                        .on_press(Message::ReloadStreaming),
                ]
                .spacing(10),
            )
            .padding(20)
            .style(theme::bento_card_style)
            .into()
        } else {
            let img_sz = match cols {
                1 => 220.0,
                2 => 148.0,
                3 => 176.0,
                _ => 188.0,
            };
            let mut grid = column![].spacing(12);
            let filtered_items = self.filtered_streaming_items();
            let grouped = self.stream_filter == StreamFilter::All
                && self.streaming_source == StreamingSource::MusicMp3
                && !self.streaming_query.trim().is_empty();

            if grouped {
                let sections = [
                    ReleaseCategory::StudioAlbum,
                    ReleaseCategory::SingleEp,
                    ReleaseCategory::Compilation,
                    ReleaseCategory::Live,
                    ReleaseCategory::Remix,
                    ReleaseCategory::Track,
                ];
                for sec in sections {
                    let bucket: Vec<&StreamingItem> = filtered_items
                        .iter()
                        .copied()
                        .filter(|it| classify_streaming_item(it) == sec)
                        .collect();
                    if bucket.is_empty() {
                        continue;
                    }
                    grid = grid.push(
                        row![
                            text(format!("{} ({})", sec.section_title(), bucket.len()))
                                .size(theme::fs(15.0))
                                .color(theme::TEXT_PRIMARY),
                            space::horizontal().width(Length::Fill),
                            button(text("Descargar sección").size(11))
                                .padding([5, 10])
                                .style(theme::toggle_pill_style(false))
                                .on_press(Message::OpenBatchDownloadModal(
                                    bucket.iter().map(|x| (*x).clone()).collect()
                                )),
                        ]
                        .align_y(Alignment::Center),
                    );
                    grid = grid.push(self.view_stream_card_grid(&bucket, cols, img_sz));
                }
            } else {
                grid = grid.push(self.view_stream_card_grid(&filtered_items, cols, img_sz));
            }
            let mut s_filters = row![].spacing(6).align_y(Alignment::Center);
            for f in StreamFilter::ALL {
                s_filters = s_filters.push(
                    button(text(f.label()).size(theme::fs(11.0)))
                        .padding([4, 9])
                        .style(theme::filter_pill_style(self.stream_filter == f))
                        .on_press(Message::SetStreamFilter(f)),
                );
            }
            s_filters = s_filters.push(space::horizontal().width(6));
            for s in StreamSort::ALL {
                s_filters = s_filters.push(
                    button(text(s.label()).size(theme::fs(11.0)))
                        .padding([4, 9])
                        .style(theme::toggle_pill_style(self.stream_sort == s))
                        .on_press(Message::SetStreamSort(s)),
                );
            }
            s_filters = s_filters.push(space::horizontal().width(6));
            s_filters = s_filters.push(
                button(text(if self.stream_select_mode { "Salir selección" } else { "Seleccionar" }).size(11))
                    .padding([4, 9])
                    .style(theme::toggle_pill_style(self.stream_select_mode))
                    .on_press(Message::ToggleStreamSelectMode),
            );
            if self.stream_select_mode {
                let sel_n = self.selected_stream_ids.len();
                s_filters = s_filters.push(
                    button(text("Todo").size(11))
                        .padding([4, 9])
                        .style(theme::toggle_pill_style(false))
                        .on_press(Message::SelectAllVisibleStreamItems),
                );
                s_filters = s_filters.push(
                    button(text("Limpiar").size(11))
                        .padding([4, 9])
                        .style(theme::toggle_pill_style(false))
                        .on_press(Message::ClearStreamSelection),
                );
                s_filters = s_filters.push(
                    button(text(format!("Descargar ({sel_n})")).size(11).color(theme::INK_ON_LIGHT))
                        .padding([4, 10])
                        .style(theme::hero_cta_button_style)
                        .on_press(Message::DownloadSelectedStreamItems),
                );
            }
            if !self.downloads.is_empty() {
                let dl_act = self.active_download_count();
                let dl_label = if dl_act > 0 {
                    format!("Descargando ({dl_act})")
                } else {
                    format!("Descargas ({})", self.downloads.len())
                };
                s_filters = s_filters.push(
                    button(
                        row![
                            icon(Icon::Download, 12.0, theme::accent_light()),
                            text(dl_label).size(11).color(theme::accent_light()),
                        ]
                        .spacing(4)
                        .align_y(Alignment::Center),
                    )
                    .padding([4, 9])
                    .style(theme::toggle_pill_style(false))
                    .on_press(Message::OpenDownloadsQueue),
                );
            }
            column![
                scrollable(s_filters).direction(scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::hidden(),
                )),
                scrollable(grid)
                    .style(theme::clean_scrollable_style)
                    .height(Length::Fill),
            ]
            .spacing(8)
            .height(Length::Fill)
            .into()
        };

        column![header, source_row, sub_filters, body]
            .spacing(10)
            .height(Length::Fill)
            .into()
    }

    fn view_eq(&self, is_mobile: bool) -> Element<'_, Message> {
        let mut presets = row![].spacing(6);
        for (i, p) in EQ_PRESETS.iter().enumerate() {
            presets = presets.push(
                button(text(p.name).size(12))
                    .padding([6, 12])
                    .style(theme::filter_pill_style(self.eq_preset_name == p.name))
                    .on_press(Message::ApplyEqPreset(i)),
            );
        }

        let per_row = if is_mobile { 2 } else { 5 };
        let mut rows_eq = column![].spacing(12);
        for chunk_start in (0..EQ_BAND_COUNT).step_by(per_row) {
            let mut r = row![].spacing(12);
            for i in chunk_start..(chunk_start + per_row).min(EQ_BAND_COUNT) {
                let g = self.eq_gains[i];
                r = r.push(
                    container(
                        column![
                            row![
                                text(format!("{} Hz", EQ_LABELS[i]))
                                    .size(12)
                                    .color(theme::TEXT_PRIMARY),
                                space::horizontal().width(Length::Fill),
                                text(format!("{g:+.1} dB"))
                                    .size(11)
                                    .color(theme::accent_light()),
                            ],
                            slider(-12.0..=12.0, g, move |v| Message::EqBandChanged(i, v))
                                .step(0.5_f32)
                                .style(theme::amber_slider_style),
                        ]
                        .spacing(8),
                    )
                    .padding(12)
                    .width(Length::FillPortion(1))
                    .style(theme::bento_card_style),
                );
            }
            rows_eq = rows_eq.push(r);
        }

        let rg_card = container(
            column![
                row![
                    column![
                        text("ReplayGain 2.0 (EBU R128)")
                            .size(15)
                            .color(theme::TEXT_PRIMARY),
                        text("Normaliza el volumen percibido (-18 LUFS) en archivos locales.")
                            .size(12)
                            .color(theme::TEXT_SECONDARY),
                    ]
                    .spacing(3)
                    .width(Length::Fill),
                    button(text(if self.rg_enabled { "Activo" } else { "Inactivo" }).size(12))
                        .padding([8, 14])
                        .style(theme::toggle_pill_style(self.rg_enabled))
                        .on_press(Message::ToggleReplayGain),
                ]
                .spacing(12)
                .align_y(Alignment::Center),
                row![
                    text(format!("Preamp {:+.1} dB", self.preamp_db))
                        .size(12)
                        .color(theme::TEXT_SECONDARY),
                    slider(-12.0..=12.0, self.preamp_db, Message::PreampChanged)
                        .step(0.5_f32)
                        .style(theme::amber_slider_style),
                ]
                .spacing(12)
                .align_y(Alignment::Center),
            ]
            .spacing(10),
        )
        .padding(16)
        .width(Length::Fill)
        .style(theme::bento_card_style);

        scrollable(
            column![
                text("Ecualizador de 10 bandas")
                    .size(22)
                    .color(theme::TEXT_PRIMARY),
                scrollable(presets).direction(scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::hidden()
                )),
                rows_eq,
                rg_card,
            ]
            .spacing(14),
        )
        .style(theme::clean_scrollable_style)
        .height(Length::Fill)
        .into()
    }

    fn view_duplicates(&self, is_mobile: bool) -> Element<'_, Message> {
        let Some(report) = &self.duplicates else {
            return container(
                text("Analizando duplicados…")
                    .size(theme::fs(15.0))
                    .color(theme::TEXT_MUTED),
            )
            .padding(24)
            .into();
        };
        let mb = report.total_reclaimable_bytes as f64 / 1_048_576.0;
        let recalc_btn = button(
            row![
                icon(Icon::Refresh, 14.0, theme::TEXT_PRIMARY),
                text("Recalcular").size(theme::fs(12.0)),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .padding([8, 14])
        .style(theme::toggle_pill_style(false))
        .on_press(Message::RefreshDuplicates);

        let title_col = column![
            row![
                icon(Icon::Duplicates, 20.0, theme::accent_light()),
                text(if is_mobile {
                    "Duplicados (lectura)"
                } else {
                    "Duplicados detectados (solo lectura)"
                })
                .size(theme::fs(if is_mobile { 17.0 } else { 20.0 }))
                .color(theme::TEXT_PRIMARY),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            text(format!(
                "{} grupos · {} redundantes · {:.1} MiB ({:.2} GiB)",
                report.duplicate_group_count,
                report.redundant_file_count,
                mb,
                mb / 1024.0
            ))
            .size(theme::fs(11.5))
            .color(theme::accent_light()),
        ]
        .spacing(3);

        let header: Element<'_, Message> = if is_mobile {
            column![title_col, recalc_btn].spacing(8).into()
        } else {
            row![title_col, space::horizontal().width(Length::Fill), recalc_btn]
                .align_y(Alignment::Center)
                .into()
        };

        let mut list = column![].spacing(10);
        for g in &report.groups {
            let mut inner = column![row![
                text(truncate(
                    &format!("{} — {}", g.artist, g.title),
                    if is_mobile { 26 } else { 64 }
                ))
                .size(theme::fs(13.5))
                .color(theme::TEXT_PRIMARY)
                .width(Length::Fill),
                text(format!(
                    "{:.1} MiB",
                    g.reclaimable_bytes as f64 / 1_048_576.0
                ))
                .size(theme::fs(11.5))
                .color(theme::accent_light()),
            ]]
            .spacing(6);

            for t in &g.tracks {
                let keep = t.path == g.recommended_keep_path;
                let badge_color = if keep {
                    theme::ACCENT_EMERALD
                } else {
                    theme::TEXT_MUTED
                };
                let badge = container(
                    text(if keep { "CONSERVAR" } else { "REDUND." })
                        .size(9)
                        .color(badge_color),
                )
                .padding([2, 8])
                .style(theme::pill_container_style(badge_color));
                let meta = text(format!(
                    "{} · {}k · {:.1} MiB",
                    t.format.to_uppercase(),
                    t.bitrate_kbps.unwrap_or(0),
                    t.file_size as f64 / 1_048_576.0
                ))
                .size(theme::fs(11.0))
                .color(theme::TEXT_SECONDARY);
                let path_txt = text(truncate(&t.path, if is_mobile { 36 } else { 60 }))
                    .size(theme::fs(10.5))
                    .color(theme::TEXT_MUTED);
                let item_row: Element<'_, Message> = if is_mobile {
                    column![
                        row![badge, meta].spacing(8).align_y(Alignment::Center),
                        path_txt,
                    ]
                    .spacing(3)
                    .into()
                } else {
                    row![badge, meta, path_txt.width(Length::Fill)]
                        .spacing(8)
                        .align_y(Alignment::Center)
                        .into()
                };
                inner = inner.push(item_row);
            }
            list = list.push(
                container(inner)
                    .padding(14)
                    .width(Length::Fill)
                    .style(theme::bento_card_style),
            );
        }

        column![
            header,
            scrollable(list)
                .style(theme::clean_scrollable_style)
                .height(Length::Fill),
        ]
        .spacing(10)
        .height(Length::Fill)
        .into()
    }

    fn view_settings(&self, is_mobile: bool) -> Element<'_, Message> {
        let gb = self.stats.total_size_bytes as f64 / 1_073_741_824.0;
        let stat_card = |label: &'static str, value: String, accent: iced::Color| {
            container(
                column![
                    text(label).size(11).color(theme::TEXT_SECONDARY),
                    text(value).size(if is_mobile { 18 } else { 22 }).color(accent),
                ]
                .spacing(4),
            )
            .padding(14)
            .width(Length::FillPortion(1))
            .style(theme::bento_card_style)
        };

        let kpis: Element<'_, Message> = if is_mobile {
            column![
                row![
                    stat_card(t("settings.kpi_tracks"), self.stats.total_tracks.to_string(), theme::TEXT_PRIMARY),
                    stat_card(t("settings.kpi_albums"), self.stats.total_albums.to_string(), theme::accent_light()),
                ]
                .spacing(10),
                row![
                    stat_card(t("settings.kpi_size"), format!("{gb:.2} GiB"), theme::TEXT_PRIMARY),
                    stat_card(t("settings.kpi_rg"), format!("{}/{}", self.stats.with_replaygain, self.stats.total_tracks), theme::ACCENT_EMERALD),
                ]
                .spacing(10),
            ]
            .spacing(10)
            .into()
        } else {
            row![
                stat_card(t("settings.kpi_tracks"), self.stats.total_tracks.to_string(), theme::TEXT_PRIMARY),
                stat_card(t("settings.kpi_albums"), self.stats.total_albums.to_string(), theme::accent_light()),
                stat_card(t("settings.kpi_size"), format!("{gb:.2} GiB"), theme::TEXT_PRIMARY),
                stat_card(t("settings.kpi_moodbars"), self.stats.with_moodbar.to_string(), theme::ACCENT_EMERALD),
                stat_card(
                    t("settings.kpi_rg"),
                    format!("{}/{}", self.stats.with_replaygain, self.stats.total_tracks),
                    theme::accent(),
                ),
            ]
            .spacing(12)
            .into()
        };

        let mut folder_rows = column![].spacing(6);
        if self.ui_settings.music_dirs.is_empty() {
            folder_rows = folder_rows.push(
                text(t("settings.folders_empty"))
                    .size(theme::fs(12.0))
                    .color(theme::TEXT_MUTED),
            );
        } else {
            for (i, dir) in self.ui_settings.music_dirs.iter().enumerate() {
                folder_rows = folder_rows.push(
                    row![
                        text(truncate(dir, if is_mobile { 30 } else { 64 }))
                            .size(theme::fs(12.5))
                            .color(theme::TEXT_SECONDARY)
                            .width(Length::Fill),
                        tip(
                            button(icon(Icon::Close, 14.0, theme::ACCENT_CORAL))
                                .padding(6)
                                .style(theme::ghost_icon_button_style)
                                .on_press(Message::RemoveMusicDir(i)),
                            t("tip.folder_remove"),
                            TipPos::Left,
                        ),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                );
            }
        }

        let add_input = tip(
            text_input(t("settings.folders_placeholder"), &self.scan_path_input)
                .on_input(Message::ScanPathChanged)
                .on_submit(Message::AddMusicDir)
                .padding([10, 14])
                .size(13)
                .width(Length::Fill)
                .style(theme::search_input_style),
            t("tip.folder_input"),
            TipPos::Top,
        );
        let add_btn = tip(
            button(text(t("settings.folders_add")).size(12.5))
                .padding([10, 14])
                .style(theme::toggle_pill_style(true))
                .on_press(Message::AddMusicDir),
            t("tip.folder_add"),
            TipPos::Top,
        );
        let scan_btn = tip(
            button(
                text(if self.scanning {
                    t("settings.folders_scanning")
                } else {
                    t("settings.folders_scan")
                })
                .size(12.5),
            )
            .padding([10, 16])
            .style(theme::hero_cta_button_style)
            .on_press(Message::StartScan),
            t("tip.folder_scan"),
            TipPos::Top,
        );
        let folder_controls: Element<'_, Message> = if is_mobile {
            column![
                add_input,
                row![add_btn, scan_btn].spacing(8),
            ]
            .spacing(8)
            .into()
        } else {
            row![add_input, add_btn, scan_btn].spacing(8).into()
        };

        let downloads_input = tip(
            text_input(t("settings.downloads_placeholder"), &self.ui_settings.downloads_dir)
                .on_input(Message::DownloadsPathChanged)
                .padding([8, 12])
                .size(theme::fs(12.5))
                .width(Length::Fill)
                .style(theme::search_input_style),
            t("tip.downloads_dir"),
            TipPos::Top,
        );

        let scan_card = container(
            column![
                text(t("settings.folders_title"))
                    .size(15)
                    .color(theme::TEXT_PRIMARY),
                text(t("settings.folders_desc"))
                    .size(theme::fs(11.0))
                    .color(theme::TEXT_MUTED),
                folder_rows,
                folder_controls,
                space::vertical().height(4),
                text(t("settings.downloads_label"))
                    .size(theme::fs(12.0))
                    .color(theme::TEXT_SECONDARY),
                downloads_input,
                text(format!("SQLite: {}", self.db_path.display()))
                    .size(11)
                    .color(theme::TEXT_MUTED),
            ]
            .spacing(10),
        )
        .padding(16)
        .width(Length::Fill)
        .style(theme::bento_card_style);

        let rg_progress_ratio = if self.rg_total > 0 {
            self.rg_done as f32 / self.rg_total as f32
        } else if self.stats.total_tracks > 0 {
            self.stats.with_replaygain as f32 / self.stats.total_tracks as f32
        } else {
            0.0
        };

        let rg_card = container(
            column![
                row![
                    column![
                        text(t("settings.rg_title"))
                            .size(14)
                            .color(theme::TEXT_PRIMARY),
                        text(t("settings.rg_desc"))
                            .size(11)
                            .color(theme::TEXT_SECONDARY),
                    ]
                    .spacing(3)
                    .width(Length::Fill),
                    tip(
                        if self.rg_running {
                            button(text(t("settings.rg_pause")).size(12))
                                .padding([8, 16])
                                .style(theme::toggle_pill_style(true))
                                .on_press(Message::CancelReplayGain)
                        } else {
                            button(text(t("settings.rg_analyze")).size(12))
                                .padding([8, 16])
                                .style(theme::hero_cta_button_style)
                                .on_press(Message::StartReplayGain)
                        },
                        t("tip.rg_action"),
                        TipPos::Left,
                    ),
                ]
                .align_y(Alignment::Center)
                .spacing(12),
                iced::widget::progress_bar(0.0..=1.0, rg_progress_ratio),
                text(if self.rg_running {
                    format!("{}/{} — +{}", self.rg_done, self.rg_total, self.rg_saved)
                } else {
                    format!(
                        "{}/{} ({:.1}%)",
                        self.stats.with_replaygain,
                        self.stats.total_tracks,
                        rg_progress_ratio * 100.0
                    )
                })
                .size(12)
                .color(theme::TEXT_MUTED),
            ]
            .spacing(10),
        )
        .padding(16)
        .width(Length::Fill)
        .style(theme::bento_card_style);

        let about_card = container(
            column![
                text(format!("{} — Ainsuca v{}", t("settings.about_title"), ainsuca_online::CURRENT_VERSION))
                    .size(theme::fs(14.0))
                    .color(theme::TEXT_PRIMARY),
                text(t("settings.about_desc"))
                    .size(theme::fs(11.5))
                    .color(theme::TEXT_SECONDARY),
                text(format!("{}: {}", t("settings.status_label"), self.toast))
                    .size(theme::fs(11.5))
                    .color(theme::TEXT_MUTED),
            ]
            .spacing(6),
        )
        .padding(16)
        .width(Length::Fill)
        .style(theme::bento_card_style);

        scrollable(
            column![
                text(t("settings.title"))
                    .size(theme::fs(22.0))
                    .color(theme::TEXT_PRIMARY),
                scan_card,
                kpis,
                self.view_appearance_settings(is_mobile),
                rg_card,
                self.view_taste_settings_card(is_mobile),
                self.view_plugins_settings_card(),
                self.view_updater_settings_card(),
                self.view_debug_settings_card(),
                about_card,
            ]
            .spacing(14),
        )
        .style(theme::clean_scrollable_style)
        .height(Length::Fill)
        .into()
    }

    fn view_mobile_player(&self) -> Element<'_, Message> {
        let is_playing = self.snap.state == PlaybackState::Playing;
        let shuffle_active = self.queue.is_shuffle();
        let repeat_active = self.queue.repeat_mode() != RepeatMode::Off;
        let repeat_icon = match self.queue.repeat_mode() {
            RepeatMode::One => Icon::RepeatOne,
            _ => Icon::Repeat,
        };
        let (title, sub, cover_key, fallback) = if let Some(meta) = &self.now_playing {
            (
                truncate(&meta.title, 34),
                truncate(&meta.artist, 36),
                meta.cover_key.as_deref(),
                meta.cover_fallback.clone(),
            )
        } else {
            (
                t("player.ready").into(),
                t("player.ready_sub").into(),
                None,
                "A".into(),
            )
        };

        let dur_ms = self.snap.duration_ms.unwrap_or(0);
        let progress = if dur_ms > 0 {
            self.snap.position_ms as f32 / dur_ms as f32
        } else {
            0.0
        };
        let seek_bar = tip(
            canvas(MoodbarSeekBar {
                mood: self.current_mood.as_ref(),
                progress,
                is_live: self.snap.is_live,
                pulse_phase: self.pulse_phase,
                playing: is_playing,
                on_seek: Box::new(Message::SeekRatio),
            })
            .width(Length::Fill)
            .height(20),
            t("tip.seek"),
            TipPos::Top,
        );

        let meta_row = tip(
            button(
                row![
                    self.cover_element(cover_key, &fallback, 44.0, 10.0),
                    column![
                        text(title).size(theme::fs(14.5)).color(theme::TEXT_PRIMARY),
                        text(sub).size(theme::fs(12.0)).color(theme::TEXT_SECONDARY),
                    ]
                    .spacing(2)
                    .width(Length::Fill),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .padding(2)
            .width(Length::Fill)
            .style(theme::ghost_icon_button_style)
            .on_press(Message::OpenNowPlaying),
            t("tip.now_playing"),
            TipPos::Top,
        );

        let transport_row = row![
            tip(
                button(icon(
                    Icon::Shuffle,
                    19.0,
                    if shuffle_active {
                        theme::accent_light()
                    } else {
                        theme::TEXT_SECONDARY
                    }
                ))
                .padding(8)
                .style(theme::ghost_icon_button_style)
                .on_press(Message::ToggleShuffle),
                t("tip.shuffle"),
                TipPos::Top,
            ),
            tip(
                button(icon(Icon::Prev, 21.0, theme::TEXT_PRIMARY))
                    .padding(8)
                    .style(theme::ghost_icon_button_style)
                    .on_press(Message::PrevTrack),
                t("tip.prev"),
                TipPos::Top,
            ),
            tip(
                button(icon(
                    if is_playing { Icon::Pause } else { Icon::Play },
                    21.0,
                    theme::INK_ON_LIGHT
                ))
                .width(46)
                .height(46)
                .style(theme::play_circle_style)
                .on_press(Message::TogglePlayPause),
                t("tip.play_pause"),
                TipPos::Top,
            ),
            tip(
                button(icon(Icon::Next, 21.0, theme::TEXT_PRIMARY))
                    .padding(8)
                    .style(theme::ghost_icon_button_style)
                    .on_press(Message::NextTrack),
                t("tip.next"),
                TipPos::Top,
            ),
            tip(
                button(icon(
                    repeat_icon,
                    19.0,
                    if repeat_active {
                        theme::accent_light()
                    } else {
                        theme::TEXT_SECONDARY
                    }
                ))
                .padding(8)
                .style(theme::ghost_icon_button_style)
                .on_press(Message::CycleRepeat),
                t("tip.repeat"),
                TipPos::Top,
            ),
        ]
        .spacing(12)
        .align_y(Alignment::Center);

        container(
            column![
                seek_bar,
                meta_row,
                container(transport_row).width(Length::Fill).center_x(Length::Fill),
            ]
            .spacing(6),
        )
        .width(Length::Fill)
        .padding([9, 12])
        .style(theme::floating_player_style)
        .into()
    }

    fn view_floating_player(&self, compact: bool) -> Element<'_, Message> {
        let left_inner: Element<'_, Message> = if let Some(meta) = &self.now_playing {
            let (badge_txt, badge_color) = if self.stream_resolving {
                ("RESOLVIENDO…".to_string(), theme::accent_light())
            } else if self.snap.buffering {
                (format!("BUFFER · {}ms", self.snap.buffer_ms), theme::accent_light())
            } else if self.snap.last_error.is_some() && meta.is_remote {
                ("ERROR".to_string(), theme::ACCENT_CORAL)
            } else if meta.is_live {
                (meta.badge.clone(), theme::ACCENT_CORAL)
            } else if meta.is_remote {
                (meta.badge.clone(), theme::ACCENT_EMERALD)
            } else {
                (meta.badge.clone(), theme::accent_light())
            };
            row![
                self.cover_element(meta.cover_key.as_deref(), &meta.cover_fallback, 58.0, 12.0),
                column![
                    text(truncate(&meta.title, 26))
                        .size(14)
                        .color(theme::TEXT_PRIMARY),
                    text(truncate(&meta.subtitle, 28))
                        .size(11)
                        .color(theme::TEXT_SECONDARY),
                    container(text(badge_txt).size(9).color(badge_color))
                        .padding([2, 7])
                        .style(theme::pill_container_style(badge_color)),
                ]
                .spacing(2),
            ]
            .spacing(12)
            .align_y(Alignment::Center)
            .into()
        } else {
            row![
                canvas(PlaceholderCover::from_label("A", 12.0))
                    .width(58)
                    .height(58),
                column![
                    text(t("player.ready"))
                        .size(14)
                        .color(theme::TEXT_SECONDARY),
                    text(truncate(
                        if self.toast.is_empty() {
                            t("player.ready_sub")
                        } else {
                            &self.toast
                        },
                        28
                    ))
                    .size(11)
                    .color(theme::TEXT_MUTED),
                ]
                .spacing(2),
            ]
            .spacing(12)
            .align_y(Alignment::Center)
            .into()
        };

        let left_rx: Element<'_, Message> = if let Some(uid) = self.current_track_uid() {
            self.view_reaction_buttons(
                &uid,
                true,
                Message::ReactCurrent("fav"),
                Message::ReactCurrent("like"),
                Message::ReactCurrent("dislike"),
            )
        } else {
            space::horizontal().width(0).into()
        };

        let left = row![
            tip(
                button(left_inner)
                    .padding(2)
                    .width(Length::Fill)
                    .style(theme::ghost_icon_button_style)
                    .on_press(Message::OpenNowPlaying),
                t("tip.now_playing"),
                TipPos::Top,
            ),
            left_rx,
        ]
        .spacing(4)
        .align_y(Alignment::Center)
        .width(Length::FillPortion(3));

        let is_playing = self.snap.state == PlaybackState::Playing;
        let repeat_icon = match self.queue.repeat_mode() {
            RepeatMode::One => Icon::RepeatOne,
            _ => Icon::Repeat,
        };
        let shuffle_active = self.queue.is_shuffle();
        let repeat_active = self.queue.repeat_mode() != RepeatMode::Off;

        let controls = row![
            tip(
                button(icon(
                    Icon::Shuffle,
                    16.0,
                    if shuffle_active {
                        theme::accent_light()
                    } else {
                        theme::TEXT_SECONDARY
                    }
                ))
                .padding(8)
                .style(theme::ghost_icon_button_style)
                .on_press(Message::ToggleShuffle),
                t("tip.shuffle"),
                TipPos::Top,
            ),
            tip(
                button(icon(Icon::Prev, 18.0, theme::TEXT_PRIMARY))
                    .padding(8)
                    .style(theme::ghost_icon_button_style)
                    .on_press(Message::PrevTrack),
                t("tip.prev"),
                TipPos::Top,
            ),
            tip(
                button(icon(
                    if is_playing { Icon::Pause } else { Icon::Play },
                    18.0,
                    theme::INK_ON_LIGHT
                ))
                .width(42)
                .height(42)
                .style(theme::play_circle_style)
                .on_press(Message::TogglePlayPause),
                t("tip.play_pause"),
                TipPos::Top,
            ),
            tip(
                button(icon(Icon::Next, 18.0, theme::TEXT_PRIMARY))
                    .padding(8)
                    .style(theme::ghost_icon_button_style)
                    .on_press(Message::NextTrack),
                t("tip.next"),
                TipPos::Top,
            ),
            tip(
                button(icon(
                    repeat_icon,
                    16.0,
                    if repeat_active {
                        theme::accent_light()
                    } else {
                        theme::TEXT_SECONDARY
                    }
                ))
                .padding(8)
                .style(theme::ghost_icon_button_style)
                .on_press(Message::CycleRepeat),
                t("tip.repeat"),
                TipPos::Top,
            ),
        ]
        .spacing(10)
        .align_y(Alignment::Center);

        let dur_ms = self.snap.duration_ms.unwrap_or(0);
        let progress = if dur_ms > 0 {
            self.snap.position_ms as f32 / dur_ms as f32
        } else {
            0.0
        };
        let mood_bar = tip(
            canvas(MoodbarSeekBar {
                mood: self.current_mood.as_ref(),
                progress,
                is_live: self.snap.is_live,
                pulse_phase: self.pulse_phase,
                playing: is_playing,
                on_seek: Box::new(Message::SeekRatio),
            })
            .width(Length::Fill)
            .height(24),
            t("tip.seek"),
            TipPos::Top,
        );

        let seek_row = row![
            text(if self.snap.is_live {
                "LIVE".into()
            } else {
                format_ms(self.snap.position_ms)
            })
            .size(11)
            .color(if self.snap.is_live {
                theme::ACCENT_CORAL
            } else {
                theme::TEXT_SECONDARY
            })
            .width(38),
            mood_bar,
            text(if self.snap.is_live {
                "∞".into()
            } else {
                format_ms(dur_ms)
            })
            .size(11)
            .color(theme::TEXT_SECONDARY)
            .width(38),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .width(Length::Fill);

        let center = column![controls, seek_row]
            .spacing(5)
            .align_x(Alignment::Center)
            .width(Length::FillPortion(6));

        let right = row![
            tip(
                button(icon(
                    Icon::Lyrics,
                    16.0,
                    if self.page == Page::NowPlaying && self.stage_mode == StageMode::Lyrics {
                        theme::accent_light()
                    } else {
                        theme::TEXT_SECONDARY
                    }
                ))
                .padding(if compact { 5 } else { 7 })
                .style(theme::ghost_icon_button_style)
                .on_press(Message::OpenLyrics),
                t("tip.lyrics"),
                TipPos::Top,
            ),
            tip(
                button(icon(
                    Icon::Expand,
                    16.0,
                    if self.page == Page::NowPlaying {
                        theme::accent_light()
                    } else {
                        theme::TEXT_SECONDARY
                    }
                ))
                .padding(if compact { 5 } else { 7 })
                .style(theme::ghost_icon_button_style)
                .on_press(Message::OpenNowPlaying),
                t("tip.expand"),
                TipPos::Top,
            ),
            tip(
                button(icon(
                    Icon::Eq,
                    16.0,
                    if self.page == Page::Eq {
                        theme::accent_light()
                    } else {
                        theme::TEXT_SECONDARY
                    }
                ))
                .padding(if compact { 5 } else { 7 })
                .style(theme::ghost_icon_button_style)
                .on_press(Message::Navigate(Page::Eq)),
                t("tip.eq"),
                TipPos::Top,
            ),
            tip(
                button(icon(
                    if self.muted {
                        Icon::VolumeMute
                    } else {
                        Icon::VolumeHigh
                    },
                    17.0,
                    theme::TEXT_PRIMARY
                ))
                .padding(if compact { 5 } else { 7 })
                .style(theme::ghost_icon_button_style)
                .on_press(Message::ToggleMute),
                t("tip.mute"),
                TipPos::Top,
            ),
            tip(
                slider(0.0..=1.5, self.volume, Message::VolumeChanged)
                    .step(0.02_f32)
                    .width(if compact { 60 } else { 92 })
                    .style(theme::amber_slider_style),
                t("tip.volume"),
                TipPos::Top,
            ),
            text(format!("{:>3}%", (self.volume * 100.0).round() as i32))
                .size(11)
                .color(theme::TEXT_SECONDARY)
                .width(34),
        ]
        .spacing(2)
        .align_y(Alignment::Center)
        .width(Length::FillPortion(3));

        container(
            row![left, center, right]
                .spacing(12)
                .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .height(92)
        .padding([12, 18])
        .style(theme::floating_player_style)
        .into()
    }
}

fn main() -> iced::Result {
    if ainsuca_online::region::is_region_restricted_offline() {
        eprintln!("Ainsuca no está disponible en tu región (IL) por política de distribución del proyecto.");
        std::process::exit(45);
    }
    iced::application(AinsucaApp::boot, AinsucaApp::update, AinsucaApp::view)
        .title(|state: &AinsucaApp| {
            if let Some(np) = &state.now_playing {
                format!("Ainsuca — {}", np.title)
            } else {
                "Ainsuca — Reproductor de música".to_string()
            }
        })
        .theme(|_state: &AinsucaApp| theme::app_theme())
        .subscription(AinsucaApp::subscription)
        .window(window::Settings {
            size: Size::new(1280.0, 820.0),
            min_size: Some(Size::new(360.0, 600.0)),
            ..Default::default()
        })
        .run()
}
