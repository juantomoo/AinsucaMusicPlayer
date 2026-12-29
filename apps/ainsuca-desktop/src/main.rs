mod covers;
mod icons;
mod theme;
mod widgets;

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
    AlbumSummary, ArtistSummary, DuplicateReport, LibraryDb, LibraryStats, Moodbar, Track,
    find_duplicates, scan_directory,
};
use ainsuca_online::{
    ArchiveCategory, AudiusGenre, RADIO_CATEGORIES, RadioCategory, RadioStation, StreamingItem,
    StreamingKind, StreamingSource, fetch_archive_albums, fetch_archive_tracks,
    fetch_audius_tracks, fetch_hearthis_tracks, fetch_radio_browser,
};
use ainsuca_queue::{PlayQueue, RepeatMode};
use iced::widget::{
    button, canvas, column, container, image as img_widget, row, scrollable, slider, space, stack,
    text, text_input,
};
use iced::{
    Alignment, ContentFit, Element, Length, Size, Subscription, Task, keyboard, time, window,
};

use covers::CoverCache;
use icons::{Icon, icon};
use widgets::{AinsucaLogo, MoodbarSeekBar, ObsidianBackdrop, PlaceholderCover};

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

#[derive(Debug, Clone)]
struct NowPlayingMeta {
    title: String,
    subtitle: String,
    badge: String,
    cover_key: Option<String>,
    cover_fallback: String,
    is_live: bool,
    is_remote: bool,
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
    ArchiveTracksLoaded {
        album: StreamingItem,
        result: Result<Vec<StreamingItem>, String>,
    },
}

#[derive(Debug, Clone)]
enum Message {
    Tick,
    Navigate(Page),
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
    SelectAudiusGenre(AudiusGenre),
    SelectArchiveCategory(ArchiveCategory),
    ReloadStreaming,
    OpenStreamingItem(StreamingItem),
    CloseArchiveAlbum,
    PlayArchiveTrack(StreamingItem),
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
    StartScan,
    StartReplayGain,
    CancelReplayGain,
    RefreshDuplicates,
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
    pulse_phase: f32,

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
    radio_stations: Vec<RadioStation>,
    radio_loading: bool,
    radio_error: Option<String>,
    radio_req_id: u64,
    radio_loaded_once: bool,

    // Streaming abierto (Audius + HearThis + Archive.org)
    streaming_source: StreamingSource,
    audius_genre: AudiusGenre,
    archive_cat: ArchiveCategory,
    streaming_query: String,
    streaming_items: Vec<StreamingItem>,
    streaming_loading: bool,
    streaming_error: Option<String>,
    streaming_req_id: u64,
    streaming_loaded_once: bool,
    selected_archive: Option<(StreamingItem, Vec<StreamingItem>)>,
    archive_loading: bool,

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
    scanning: bool,
    rg_running: bool,
    rg_done: usize,
    rg_total: usize,
    rg_saved: usize,
    rg_cancel: Option<Arc<AtomicBool>>,
    bg_rx: Option<mpsc::Receiver<BgEvent>>,
    bg_tx: mpsc::Sender<BgEvent>,

    toast: String,
}

fn default_db_path() -> PathBuf {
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

fn default_music_dir() -> String {
    let candidate = PathBuf::from("/home/juan/Datos/Datos Juan/Music");
    if candidate.is_dir() {
        return candidate.to_string_lossy().into_owned();
    }
    if let Ok(home) = std::env::var("HOME") {
        let m = PathBuf::from(home).join("Music");
        if m.is_dir() {
            return m.to_string_lossy().into_owned();
        }
    }
    String::new()
}

fn track_to_play_item(t: &Track) -> PlayItem {
    PlayItem {
        path: PathBuf::from(&t.path),
        rg_gain_db: t.rg_track_gain_db,
        rg_peak: t.rg_track_peak,
        is_live: false,
        referer: None,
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

impl AinsucaApp {
    fn boot() -> (Self, Task<Message>) {
        let db_path = default_db_path();
        let db = LibraryDb::open(&db_path).expect("no se pudo abrir la base de datos de Ainsuca");
        let engine = EngineHandle::spawn_pipewire();
        let volume = 0.85_f32;
        let _ = engine.send(EngineCommand::SetVolume(volume));
        let _ = engine.send(EngineCommand::SetReplayGainEnabled(true));
        let (bg_tx, bg_rx) = mpsc::channel::<BgEvent>();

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

        let mut app = Self {
            db_path,
            db,
            engine,
            queue: PlayQueue::default(),
            covers: CoverCache::new(),
            snap: PlaybackSnapshot::default(),
            now_playing: None,
            pulse_phase: 0.0,
            page: if stats.total_tracks > 0 {
                Page::Home
            } else {
                Page::Settings
            },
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
            radio_stations: Vec::new(),
            radio_loading: false,
            radio_error: None,
            radio_req_id: 0,
            radio_loaded_once: false,
            streaming_source: StreamingSource::Audius,
            audius_genre: AudiusGenre::All,
            archive_cat: ArchiveCategory::Netlabels,
            streaming_query: String::new(),
            streaming_items: Vec::new(),
            streaming_loading: false,
            streaming_error: None,
            streaming_req_id: 0,
            streaming_loaded_once: false,
            selected_archive: None,
            archive_loading: false,
            current_mood: None,
            last_transitions: 0,
            last_eos: 0,
            volume,
            muted: false,
            pre_mute_volume: volume,
            rg_enabled: true,
            preamp_db: 0.0,
            eq_gains: [0.0; EQ_BAND_COUNT],
            eq_preset_name: "Plano",
            scan_path_input: default_music_dir(),
            scanning: false,
            rg_running: false,
            rg_done: 0,
            rg_total: 0,
            rg_saved: 0,
            rg_cancel: None,
            bg_rx: Some(bg_rx),
            bg_tx,
            toast: "Listo para reproducir".into(),
        };

        app.reload_library_views();
        app.request_home_covers();
        (app, Task::none())
    }

    fn reload_library_views(&mut self) {
        if let Ok(s) = self.db.stats() {
            self.stats = s;
        }
        let q = self.search_query.trim();
        let q_opt = if q.is_empty() { None } else { Some(q) };

        if let Ok(a) = self.db.list_albums(q_opt) {
            self.albums = a;
            self.albums_visible = INITIAL_ALBUMS_SHOWN.min(self.albums.len());
        }
        self.tracks = if q.is_empty() {
            self.db.list_tracks(None).unwrap_or_default()
        } else {
            self.db.search(q, 2_000).unwrap_or_default()
        };
        self.tracks_visible = INITIAL_TRACKS_SHOWN.min(self.tracks.len());

        self.featured_tracks = self.db.list_top_tracks(8).unwrap_or_default();

        if let Ok(artists) = self.db.list_artist_summaries(q_opt) {
            self.artists = artists;
            if self.selected_artist.is_none()
                && let Some(first) = self.artists.first()
            {
                let name = first.artist.clone();
                self.artist_tracks = self.db.list_tracks_by_artist(&name).unwrap_or_default();
                self.selected_artist = Some(name);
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
        // Prioriza álbumes con portada y/o FLAC para que el Inicio Obsidian luzca vibrante.
        let picks: Vec<AlbumSummary> = self.home_showcase_albums();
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

    fn play_current_from_queue(&mut self) {
        if let Some(track) = self.queue.current().cloned() {
            let item = track_to_play_item(&track);
            let _ = self.engine.send(EngineCommand::PlayNow(item));
            self.sync_upcoming();
            self.load_current_mood();
            self.request_track_cover(&track);
            let _ = self.db.increment_play_count(track.id);
            let rg_label = match (self.rg_enabled, track.rg_track_gain_db) {
                (true, Some(g)) => format!("{} · RG {g:+.1} dB", track.format.to_uppercase()),
                _ => track.format.to_uppercase(),
            };
            self.now_playing = Some(NowPlayingMeta {
                title: track.title.clone(),
                subtitle: format!("{} · {}", track.artist, track.album),
                badge: rg_label,
                cover_key: Some(format!("alb:{}::{}", track.artist, track.album)),
                cover_fallback: track.album.clone(),
                is_live: false,
                is_remote: false,
            });
            self.toast = format!("{} — {}", track.artist, track.title);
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
            self.queue.set_shuffle(true);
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
        self.selected_archive = None;
        let tx = self.bg_tx.clone();
        thread::spawn(move || {
            let res = match src {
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

    fn load_archive_album(&mut self, album: StreamingItem) {
        self.archive_loading = true;
        let id = album.id.clone();
        let tx = self.bg_tx.clone();
        thread::spawn(move || {
            let res = fetch_archive_tracks(&id).map_err(|e| e.to_string());
            let _ = tx.send(BgEvent::ArchiveTracksLoaded { album, result: res });
        });
    }

    fn play_radio_station(&mut self, st: RadioStation) {
        let item = PlayItem::from_stream(st.stream_url.clone(), None, true, None);
        let _ = self.engine.send(EngineCommand::PlayNow(item));
        self.current_mood = None;
        let cover_key = format!("rad:{}", st.id);
        if let Some(ref url) = st.artwork_url {
            self.covers.request_url(cover_key.clone(), url.clone());
        }
        let codec_info = if st.bitrate_kbps > 0 {
            format!("{} {}k", st.codec, st.bitrate_kbps)
        } else {
            st.codec.clone()
        };
        self.now_playing = Some(NowPlayingMeta {
            title: st.name.clone(),
            subtitle: format!("{} · {}", st.source, st.country),
            badge: format!("EN VIVO · {codec_info}"),
            cover_key: st.artwork_url.as_ref().map(|_| cover_key),
            cover_fallback: st.name.clone(),
            is_live: true,
            is_remote: true,
        });
        self.toast = format!("Radio en vivo: {}", st.name);
    }

    fn play_streaming_track(&mut self, item: StreamingItem) {
        let Some(url) = item.stream_url.clone() else {
            return;
        };
        let play = PlayItem::from_stream(url, item.referer.clone(), false, item.duration_ms);
        let _ = self.engine.send(EngineCommand::PlayNow(play));
        self.current_mood = None;
        let cover_key = format!("str:{}", item.id);
        if let Some(ref art) = item.artwork_url {
            self.covers.request_url(cover_key.clone(), art.clone());
        }
        self.now_playing = Some(NowPlayingMeta {
            title: item.title.clone(),
            subtitle: format!("{} · {}", item.artist, item.source),
            badge: item.source.to_uppercase(),
            cover_key: item.artwork_url.as_ref().map(|_| cover_key),
            cover_fallback: item.title.clone(),
            is_live: false,
            is_remote: true,
        });
        self.toast = format!("Streaming: {} — {}", item.artist, item.title);
    }

    fn start_scan(&mut self) {
        if self.scanning {
            return;
        }
        let dir = PathBuf::from(self.scan_path_input.trim());
        if !dir.is_dir() {
            self.toast = "La carpeta indicada no existe".into();
            return;
        }
        self.scanning = true;
        self.toast = "Escaneando biblioteca…".into();
        let db_path = self.db_path.clone();
        let tx = self.bg_tx.clone();
        thread::spawn(move || {
            let res = (|| {
                let mut db = LibraryDb::open(&db_path)?;
                scan_directory(&mut db, &dir, false)
            })();
            match res {
                Ok(r) => {
                    let _ = tx.send(BgEvent::ScanDone {
                        added: r.added_or_updated,
                        skipped: r.skipped_unchanged,
                        elapsed_ms: r.elapsed_ms,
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
            self.toast = "Todas las pistas ya tienen ReplayGain 2.0".into();
            return;
        }
        let total = targets.len();
        self.rg_running = true;
        self.rg_done = 0;
        self.rg_saved = 0;
        self.rg_total = total;
        let cancel = Arc::new(AtomicBool::new(false));
        self.rg_cancel = Some(Arc::clone(&cancel));
        self.toast = format!("Analizando {total} pistas (guarda cada 25)…");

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
            let mut batch: Vec<(i64, f64, f64)> = Vec::with_capacity(25);
            let mut db_opt = LibraryDb::open(&db_path).ok();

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
                    if batch.len() >= 25 {
                        if let Some(ref mut db) = db_opt
                            && let Ok(n) = db.update_replaygain_batch(&batch)
                        {
                            saved += n;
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

            if !batch.is_empty()
                && let Some(ref mut db) = db_opt
                && let Ok(n) = db.update_replaygain_batch(&batch)
            {
                saved += n;
            }
            let _ = tx.send(BgEvent::RgDone {
                saved,
                total,
                errors: errs.load(Ordering::Relaxed),
                canceled: cancel.load(Ordering::Relaxed),
            });
        });
    }

    fn drain_bg_events(&mut self) {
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
                        self.toast = format!("Error al escanear: {err}");
                    } else {
                        self.reload_library_views();
                        self.request_home_covers();
                        self.duplicates = None;
                        self.toast = format!(
                            "Escaneo listo ({elapsed_ms} ms): +{added} act., {skipped} sin cambios"
                        );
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
                    self.reload_library_views();
                    self.toast = if canceled {
                        format!("ReplayGain pausado: {saved} guardadas")
                    } else {
                        format!("ReplayGain listo: {saved}/{total} ({errors} omitidas)")
                    };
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
                            self.radio_stations = stations;
                            self.radio_error = None;
                        }
                        Err(e) => {
                            self.radio_error = Some(e);
                        }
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
                            self.streaming_items = items;
                            self.streaming_error = None;
                        }
                        Err(e) => {
                            self.streaming_error = Some(e);
                        }
                    }
                }
                BgEvent::ArchiveTracksLoaded { album, result } => {
                    self.archive_loading = false;
                    match result {
                        Ok(tracks) => {
                            self.selected_archive = Some((album, tracks));
                        }
                        Err(e) => {
                            self.toast = format!("Error cargando Archive.org: {e}");
                        }
                    }
                }
            }
        }
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Tick => {
                self.snap = self.engine.snapshot();
                if self.snap.is_live && self.snap.state == PlaybackState::Playing {
                    self.pulse_phase += 0.22;
                }
                if self.snap.auto_transitions > self.last_transitions {
                    let delta = self.snap.auto_transitions - self.last_transitions;
                    self.last_transitions = self.snap.auto_transitions;
                    for _ in 0..delta {
                        if let Some(t) = self.queue.advance().cloned() {
                            let _ = self.db.increment_play_count(t.id);
                            self.request_track_cover(&t);
                            self.now_playing = Some(NowPlayingMeta {
                                title: t.title.clone(),
                                subtitle: format!("{} · {}", t.artist, t.album),
                                badge: t.format.to_uppercase(),
                                cover_key: Some(format!("alb:{}::{}", t.artist, t.album)),
                                cover_fallback: t.album.clone(),
                                is_live: false,
                                is_remote: false,
                            });
                        }
                    }
                    self.load_current_mood();
                    self.sync_upcoming();
                }
                if self.snap.eos_events > self.last_eos {
                    self.last_eos = self.snap.eos_events;
                }
                self.covers.poll();
                self.drain_bg_events();
            }
            Message::Navigate(page) => {
                self.page = page;
                match page {
                    Page::Home => self.request_home_covers(),
                    Page::Albums => self.request_visible_album_covers(),
                    Page::Duplicates if self.duplicates.is_none() => {
                        let all = self.db.list_tracks(None).unwrap_or_default();
                        self.duplicates = Some(find_duplicates(all));
                    }
                    Page::Radio if !self.radio_loaded_once => self.load_radio(),
                    Page::Streaming if !self.streaming_loaded_once => self.load_streaming(),
                    _ => {}
                }
            }
            Message::SearchChanged(q) => match self.page {
                Page::Radio => self.radio_query = q,
                Page::Streaming => self.streaming_query = q,
                _ => {
                    self.search_query = q;
                    self.selected_album = None;
                    self.reload_library_views();
                }
            },
            Message::SubmitSearch => match self.page {
                Page::Radio => self.load_radio(),
                Page::Streaming => self.load_streaming(),
                _ => {}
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
            Message::PlayTrack(t) => {
                self.play_collection(vec![t], 0);
            }
            Message::EnqueueTrack(t) => {
                let label = t.title.clone();
                self.queue.push(t);
                self.sync_upcoming();
                self.toast = format!("Añadida a la cola: {label}");
            }
            Message::PlayNextTrack(t) => {
                let label = t.title.clone();
                self.queue.play_next(t);
                self.sync_upcoming();
                self.toast = format!("Sonará siguiente: {label}");
            }
            Message::JumpQueue(idx) => {
                if self.queue.jump_to(idx).is_ok() {
                    self.play_current_from_queue();
                }
            }
            Message::RemoveQueue(idx) => {
                if self.queue.remove_at_order_pos(idx).is_ok() {
                    self.sync_upcoming();
                }
            }
            Message::MoveQueueUp(idx) => {
                if idx > 0 && self.queue.move_order(idx, idx - 1).is_ok() {
                    self.sync_upcoming();
                }
            }
            Message::MoveQueueDown(idx) => {
                if idx + 1 < self.queue.len() && self.queue.move_order(idx, idx + 1).is_ok() {
                    self.sync_upcoming();
                }
            }
            Message::ClearQueue => {
                self.queue.clear();
                let _ = self.engine.send(EngineCommand::Stop);
                self.current_mood = None;
                self.now_playing = None;
            }
            Message::UndoQueue => {
                if self.queue.undo() {
                    self.sync_upcoming();
                }
            }
            Message::RedoQueue => {
                if self.queue.redo() {
                    self.sync_upcoming();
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
                self.streaming_source = src;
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
            Message::ReloadStreaming => self.load_streaming(),
            Message::OpenStreamingItem(item) => match item.kind {
                StreamingKind::Track => self.play_streaming_track(item),
                StreamingKind::Album => self.load_archive_album(item),
            },
            Message::CloseArchiveAlbum => self.selected_archive = None,
            Message::PlayArchiveTrack(item) => self.play_streaming_track(item),
            Message::TogglePlayPause => match self.snap.state {
                PlaybackState::Playing => {
                    let _ = self.engine.send(EngineCommand::Pause);
                }
                PlaybackState::Paused => {
                    let _ = self.engine.send(EngineCommand::Resume);
                }
                PlaybackState::Stopped => {
                    if self.queue.current().is_some() {
                        self.play_current_from_queue();
                    } else if !self.tracks.is_empty() {
                        self.play_collection(self.tracks.clone(), 0);
                    }
                }
            },
            Message::NextTrack => {
                if self.queue.advance().is_some() {
                    self.play_current_from_queue();
                } else {
                    let _ = self.engine.send(EngineCommand::Stop);
                }
            }
            Message::PrevTrack => {
                if self.snap.position_ms > 3_000 {
                    let _ = self.engine.send(EngineCommand::SeekMs(0));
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
                }
            }
            Message::VolumeChanged(v) => {
                self.volume = v.clamp(0.0, 1.5);
                self.muted = self.volume <= 0.001;
                let _ = self.engine.send(EngineCommand::SetVolume(self.volume));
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
            }
            Message::ToggleShuffle => {
                let next = !self.queue.is_shuffle();
                self.queue.set_shuffle(next);
                self.sync_upcoming();
            }
            Message::CycleRepeat => {
                let next = match self.queue.repeat_mode() {
                    RepeatMode::Off => RepeatMode::All,
                    RepeatMode::All => RepeatMode::One,
                    RepeatMode::One => RepeatMode::Off,
                };
                self.queue.set_repeat_mode(next);
                self.sync_upcoming();
            }
            Message::ToggleReplayGain => {
                self.rg_enabled = !self.rg_enabled;
                let _ = self
                    .engine
                    .send(EngineCommand::SetReplayGainEnabled(self.rg_enabled));
            }
            Message::PreampChanged(db) => {
                self.preamp_db = db.clamp(-12.0, 12.0);
                let _ = self.engine.send(EngineCommand::SetPreampDb(self.preamp_db));
            }
            Message::EqBandChanged(idx, db) => {
                self.eq_gains[idx] = db.clamp(-12.0, 12.0);
                self.eq_preset_name = "Personalizado";
                let _ = self.engine.send(EngineCommand::SetEqGains(self.eq_gains));
            }
            Message::ApplyEqPreset(idx) => {
                if let Some(p) = EQ_PRESETS.get(idx) {
                    self.eq_gains = p.gains;
                    self.eq_preset_name = p.name;
                    let _ = self.engine.send(EngineCommand::SetEqGains(self.eq_gains));
                }
            }
            Message::ScanPathChanged(p) => self.scan_path_input = p,
            Message::StartScan => self.start_scan(),
            Message::StartReplayGain => self.start_replaygain_batch(),
            Message::CancelReplayGain => {
                if let Some(flag) = &self.rg_cancel {
                    flag.store(true, Ordering::Relaxed);
                }
            }
            Message::RefreshDuplicates => {
                let all = self.db.list_tracks(None).unwrap_or_default();
                self.duplicates = Some(find_duplicates(all));
            }
            Message::KeyPressed(key, mods) => {
                if mods.command() {
                    match key {
                        keyboard::Key::Character(ref c) if c.eq_ignore_ascii_case("f") => {
                            return iced::widget::operation::focus(self.search_id.clone());
                        }
                        keyboard::Key::Named(keyboard::key::Named::ArrowRight) => {
                            return self.update(Message::NextTrack);
                        }
                        keyboard::Key::Named(keyboard::key::Named::ArrowLeft) => {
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
        let ticks = time::every(Duration::from_millis(120)).map(|_| Message::Tick);
        let keys = keyboard::listen().filter_map(|event| match event {
            keyboard::Event::KeyPressed { key, modifiers, .. } => {
                Some(Message::KeyPressed(key, modifiers))
            }
            _ => None,
        });
        Subscription::batch([ticks, keys])
    }

    fn cover_element(&self, key: Option<&str>, label: &str, size: f32, radius: f32) -> Element<'_, Message> {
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
        let backdrop = canvas(ObsidianBackdrop)
            .width(Length::Fill)
            .height(Length::Fill);

        let dock = self.view_floating_dock();
        let content = match self.page {
            Page::Home => self.view_home(),
            Page::Albums => self.view_albums(),
            Page::Tracks => self.view_tracks(),
            Page::Artists => self.view_artists(),
            Page::Radio => self.view_radio(),
            Page::Streaming => self.view_streaming(),
            Page::Queue => self.view_queue(),
            Page::Eq => self.view_eq(),
            Page::Duplicates => self.view_duplicates(),
            Page::Settings => self.view_settings(),
        };

        let main_shell = container(
            column![
                self.view_top_pills(),
                container(content)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .padding([6, 22]),
            ]
            .spacing(6),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .style(theme::shell_panel_style);

        let upper = row![dock, main_shell]
            .spacing(16)
            .width(Length::Fill)
            .height(Length::Fill);

        let player = self.view_floating_player();

        let foreground = container(
            column![upper, player]
                .spacing(12)
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .padding([14, 18])
        .width(Length::Fill)
        .height(Length::Fill);

        stack![backdrop, foreground]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    fn view_floating_dock(&self) -> Element<'_, Message> {
        let dock_btn = |kind: Icon, label: &'static str, target: Page| {
            let active = self.page == target;
            let ic_color = if active {
                theme::ACCENT_AMBER_LIGHT
            } else {
                theme::TEXT_SECONDARY
            };
            button(
                column![
                    icon(kind, 20.0, ic_color),
                    text(label).size(10).color(if active {
                        theme::TEXT_PRIMARY
                    } else {
                        theme::TEXT_SECONDARY
                    }),
                ]
                .spacing(4)
                .align_x(Alignment::Center)
                .width(Length::Fill),
            )
            .padding([9, 4])
            .width(64)
            .style(theme::dock_button_style(active))
            .on_press(Message::Navigate(target))
        };

        container(
            column![
                canvas(AinsucaLogo).width(42).height(42),
                space::vertical().height(6),
                dock_btn(Icon::Home, "Inicio", Page::Home),
                dock_btn(Icon::Albums, "Álbumes", Page::Albums),
                dock_btn(Icon::Tracks, "Temas", Page::Tracks),
                dock_btn(Icon::Artists, "Artistas", Page::Artists),
                dock_btn(Icon::Radio, "Radio", Page::Radio),
                dock_btn(Icon::Stream, "Stream", Page::Streaming),
                space::vertical().height(Length::Fill),
                dock_btn(Icon::Queue, "Cola", Page::Queue),
                dock_btn(Icon::Eq, "EQ", Page::Eq),
                dock_btn(Icon::Settings, "Ajustes", Page::Settings),
            ]
            .spacing(5)
            .align_x(Alignment::Center),
        )
        .width(82)
        .height(Length::Fill)
        .padding([16, 9])
        .style(theme::floating_dock_style)
        .into()
    }

    fn view_top_pills(&self) -> Element<'_, Message> {
        let pill = |label: &'static str, target: Page| {
            button(text(label).size(13))
                .padding([8, 16])
                .style(theme::filter_pill_style(self.page == target))
                .on_press(Message::Navigate(target))
        };

        let left_pills: Element<'_, Message> = match self.page {
            Page::Radio => {
                let mut r = row![].spacing(6);
                for &(cat, label) in RADIO_CATEGORIES.iter().take(6) {
                    r = r.push(
                        button(text(label).size(12))
                            .padding([7, 13])
                            .style(theme::filter_pill_style(self.radio_category == cat))
                            .on_press(Message::SelectRadioCategory(cat)),
                    );
                }
                r.into()
            }
            Page::Streaming => row![
                button(text("Audius").size(12))
                    .padding([7, 14])
                    .style(theme::filter_pill_style(
                        self.streaming_source == StreamingSource::Audius
                    ))
                    .on_press(Message::SelectStreamingSource(StreamingSource::Audius)),
                button(text("HearThis").size(12))
                    .padding([7, 14])
                    .style(theme::filter_pill_style(
                        self.streaming_source == StreamingSource::HearThis
                    ))
                    .on_press(Message::SelectStreamingSource(StreamingSource::HearThis)),
                button(text("Archive.org").size(12))
                    .padding([7, 14])
                    .style(theme::filter_pill_style(
                        self.streaming_source == StreamingSource::Archive
                    ))
                    .on_press(Message::SelectStreamingSource(StreamingSource::Archive)),
            ]
            .spacing(6)
            .into(),
            _ => row![
                pill("Inicio", Page::Home),
                pill("Álbumes", Page::Albums),
                pill("Temas", Page::Tracks),
                pill("Artistas", Page::Artists),
                pill("Duplicados", Page::Duplicates),
            ]
            .spacing(6)
            .into(),
        };

        let (search_val, search_placeholder) = match self.page {
            Page::Radio => (&self.radio_query, "Buscar emisora (Enter)…"),
            Page::Streaming => (&self.streaming_query, "Buscar música o concierto (Enter)…"),
            _ => (&self.search_query, "Buscar en biblioteca…"),
        };

        let search = container(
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
        .width(260)
        .style(theme::glass_chip_style);

        let gb = self.stats.total_size_bytes as f64 / 1_073_741_824.0;
        let status_chip = container(
            text(format!(
                "Ainsuca · {} temas · {gb:.1} GiB",
                self.stats.total_tracks
            ))
            .size(12)
            .color(theme::TEXT_SECONDARY),
        )
        .padding([8, 14])
        .style(theme::glass_chip_style);

        row![
            left_pills,
            space::horizontal().width(Length::Fill),
            search,
            status_chip,
        ]
        .spacing(10)
        .padding([16, 22])
        .align_y(Alignment::Center)
        .into()
    }

    /// Vista "Inicio" estilo Bento inspirada en Obsidian Glass (EclipseTV) pero diseñada para música.
    fn view_home(&self) -> Element<'_, Message> {
        let showcase = self.home_showcase_albums();
        let hero_opt = showcase
            .get(self.hero_index % showcase.len().max(1))
            .or_else(|| self.albums.first());

        // Columna izquierda Bento: Destacados + Continuar escuchando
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
                                .color(theme::ACCENT_AMBER_LIGHT)
                            )
                            .padding([2, 8])
                            .style(theme::pill_container_style(theme::ACCENT_AMBER)),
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
            let bar_pct = if t.mood_path.is_some() { 0.72_f32 } else { 0.35_f32 };
            continuar = continuar.push(
                button(
                    row![
                        self.cover_element(Some(&key), &t.album, 44.0, 10.0),
                        column![
                            text(truncate(&t.title, 22))
                                .size(13)
                                .color(theme::TEXT_PRIMARY),
                            text(truncate(&t.artist, 22))
                                .size(11)
                                .color(theme::TEXT_MUTED),
                            iced::widget::progress_bar(0.0..=1.0, bar_pct),
                        ]
                        .spacing(3)
                        .width(Length::Fill),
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

        let left_bento = column![destacados_card, continuar_card]
            .spacing(16)
            .width(Length::Fixed(316.0));

        // Columna derecha Bento: Hero Showcase + fila de 4 álbumes + accesos Radio/Streaming
        let hero_card: Element<'_, Message> = if let Some(hero) = hero_opt {
            let key = Self::album_cover_key(hero);
            container(
                row![
                    column![
                        container(
                            text(format!(
                                "COLECCIÓN LOCAL · {}",
                                hero.format.to_uppercase()
                            ))
                            .size(10)
                            .color(theme::ACCENT_AMBER_LIGHT)
                        )
                        .padding([4, 10])
                        .style(theme::pill_container_style(theme::ACCENT_AMBER)),
                        text(truncate(&hero.album, 28))
                            .size(34)
                            .color(theme::TEXT_PRIMARY),
                        text(format!(
                            "{} · {}{}",
                            hero.artist,
                            hero.year.map(|y| format!("{y} · ")).unwrap_or_default(),
                            track_count_label(hero.track_count)
                        ))
                        .size(14)
                        .color(theme::TEXT_SECONDARY),
                        space::vertical().height(10),
                        row![
                            button(
                                row![
                                    icon(Icon::Play, 15.0, theme::INK_ON_LIGHT),
                                    text("Reproducir").size(14),
                                ]
                                .spacing(8)
                                .align_y(Alignment::Center)
                            )
                            .padding([12, 24])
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
                            .padding([11, 18])
                            .style(theme::toggle_pill_style(false))
                            .on_press(Message::EnqueueHero),
                            button(icon(Icon::Refresh, 16.0, theme::TEXT_SECONDARY))
                                .padding([11, 12])
                                .style(theme::ghost_icon_button_style)
                                .on_press(Message::CycleHero),
                        ]
                        .spacing(10)
                        .align_y(Alignment::Center),
                    ]
                    .spacing(8)
                    .width(Length::Fill),
                    self.cover_element(Some(&key), &hero.album, 196.0, 20.0),
                ]
                .spacing(22)
                .align_y(Alignment::Center),
            )
            .padding([24, 28])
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

        let mut pick_row = row![].spacing(14);
        let grid_picks: Vec<&AlbumSummary> = showcase.iter().skip(3).take(4).collect();
        for a in &grid_picks {
            let key = Self::album_cover_key(a);
            pick_row = pick_row.push(
                button(
                    column![
                        self.cover_element(Some(&key), &a.album, 150.0, 14.0),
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

        let online_teasers = row![
            button(
                row![
                    container(icon(Icon::Radio, 22.0, theme::ACCENT_CORAL))
                        .padding(12)
                        .style(theme::pill_container_style(theme::ACCENT_CORAL)),
                    column![
                        text("Radio en vivo").size(15).color(theme::TEXT_PRIMARY),
                        text("Colombia · Radio Browser · SomaFM sin anuncios")
                            .size(12)
                            .color(theme::TEXT_SECONDARY),
                    ]
                    .spacing(2),
                ]
                .spacing(12)
                .align_y(Alignment::Center)
            )
            .padding(14)
            .width(Length::FillPortion(1))
            .style(theme::media_card_button_style)
            .on_press(Message::Navigate(Page::Radio)),
            button(
                row![
                    container(icon(Icon::Stream, 22.0, theme::ACCENT_EMERALD))
                        .padding(12)
                        .style(theme::pill_container_style(theme::ACCENT_EMERALD)),
                    column![
                        text("Streaming abierto").size(15).color(theme::TEXT_PRIMARY),
                        text("Audius · HearThis · Archive.org")
                            .size(12)
                            .color(theme::TEXT_SECONDARY),
                    ]
                    .spacing(2),
                ]
                .spacing(12)
                .align_y(Alignment::Center)
            )
            .padding(14)
            .width(Length::FillPortion(1))
            .style(theme::media_card_button_style)
            .on_press(Message::Navigate(Page::Streaming)),
        ]
        .spacing(14);

        let right_bento = column![
            hero_card,
            text("Álbumes recomendados de tu archivo")
                .size(16)
                .color(theme::TEXT_PRIMARY),
            pick_row,
            online_teasers,
        ]
        .spacing(14)
        .width(Length::Fill);

        scrollable(
            row![left_bento, right_bento]
                .spacing(18)
                .width(Length::Fill)
                .padding([4, 2]),
        )
        .style(theme::clean_scrollable_style)
        .height(Length::Fill)
        .into()
    }

    /// Grilla continua de álbumes SIN paginación (scroll infinito automático).
    fn view_albums(&self) -> Element<'_, Message> {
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

            let hero = container(
                row![
                    self.cover_element(Some(&key), &album.album, 172.0, 18.0),
                    column![
                        container(
                            text(album.format.to_uppercase())
                                .size(10)
                                .color(theme::ACCENT_AMBER_LIGHT)
                        )
                        .padding([3, 9])
                        .style(theme::pill_container_style(theme::ACCENT_AMBER)),
                        text(&album.album).size(28).color(theme::TEXT_PRIMARY),
                        text(&album.artist).size(16).color(theme::TEXT_SECONDARY),
                        text(format!(
                            "{}{} · {}",
                            album.year.map(|y| format!("{y} · ")).unwrap_or_default(),
                            track_count_label(album.track_count),
                            format_hours(album.duration_ms)
                        ))
                        .size(13)
                        .color(theme::TEXT_MUTED),
                        space::vertical().height(6),
                        row![
                            button(
                                row![
                                    icon(Icon::Play, 14.0, theme::INK_ON_LIGHT),
                                    text("Reproducir álbum").size(14),
                                ]
                                .spacing(8)
                                .align_y(Alignment::Center)
                            )
                            .padding([10, 22])
                            .style(theme::hero_cta_button_style)
                            .on_press(Message::PlayAlbum),
                            button(
                                row![
                                    icon(Icon::Plus, 14.0, theme::TEXT_PRIMARY),
                                    text("Añadir a cola").size(13),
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
                    .spacing(6),
                ]
                .spacing(22)
                .align_y(Alignment::Center),
            )
            .padding(20)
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
                                    .width(28)
                                    .color(if playing {
                                        theme::ACCENT_AMBER_LIGHT
                                    } else {
                                        theme::TEXT_MUTED
                                    }),
                                text(truncate(&t.title, 54)).size(14).width(Length::Fill),
                                text(
                                    t.rg_track_gain_db
                                        .map(|g| format!("{g:+.1} dB"))
                                        .unwrap_or_default()
                                )
                                .size(11)
                                .width(58)
                                .color(theme::TEXT_MUTED),
                                text(format_ms(t.duration_ms))
                                    .size(13)
                                    .width(46)
                                    .color(theme::TEXT_SECONDARY),
                            ]
                            .spacing(8)
                            .align_y(Alignment::Center),
                        )
                        .padding([10, 14])
                        .width(Length::Fill)
                        .style(theme::row_button_style(playing))
                        .on_press(Message::PlayTrack(t.clone())),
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

        let header = row![
            text(format!("Álbumes · {}", self.albums.len()))
                .size(22)
                .color(theme::TEXT_PRIMARY),
            space::horizontal().width(Length::Fill),
            text(if shown < self.albums.len() {
                format!("Scroll continuo · {shown} cargados de {}", self.albums.len())
            } else {
                format!("Todos los álbumes ({})", self.albums.len())
            })
            .size(12)
            .color(theme::TEXT_MUTED),
        ]
        .align_y(Alignment::Center);

        if visible.is_empty() {
            return column![
                header,
                container(
                    text("No hay álbumes que coincidan con tu búsqueda.")
                        .size(15)
                        .color(theme::TEXT_MUTED)
                )
                .padding(40)
            ]
            .spacing(12)
            .into();
        }

        let mut grid = column![].spacing(14);
        for chunk in visible.chunks(4) {
            let mut r = row![].spacing(14);
            for a in chunk {
                let key = Self::album_cover_key(a);
            let card = button(
                column![
                    container(self.cover_element(Some(&key), &a.album, 206.0, 14.0))
                        .width(Length::Fill)
                        .center_x(Length::Fill),
                        text(truncate(&a.album, 24))
                            .size(14)
                            .color(theme::TEXT_PRIMARY),
                        text(truncate(&a.artist, 26))
                            .size(12)
                            .color(theme::TEXT_SECONDARY),
                        text(format!(
                            "{} · {}",
                            track_count_label(a.track_count),
                            a.format.to_uppercase()
                        ))
                        .size(11)
                        .color(theme::TEXT_MUTED),
                    ]
                    .spacing(5),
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
            for _ in chunk.len()..4 {
                r = r.push(space::horizontal().width(Length::FillPortion(1)));
            }
            grid = grid.push(r);
        }

        if shown < self.albums.len() {
            grid = grid.push(
                container(
                    text(format!(
                        "Mostrando {shown} de {} álbumes — desliza para seguir cargando…",
                        self.albums.len()
                    ))
                    .size(12)
                    .color(theme::TEXT_MUTED),
                )
                .width(Length::Fill)
                .center_x(Length::Fill)
                .padding(18),
            );
        }

        column![
            header,
            scrollable(grid)
                .on_scroll(Message::AlbumsScrolled)
                .style(theme::clean_scrollable_style)
                .height(Length::Fill),
        ]
        .spacing(12)
        .height(Length::Fill)
        .into()
    }

    /// Lista continua de canciones SIN tope de 400 (scroll infinito automático).
    fn view_tracks(&self) -> Element<'_, Message> {
        let shown = self.tracks_visible.min(self.tracks.len());
        let header = row![
            text(format!("Canciones · {}", self.tracks.len()))
                .size(22)
                .color(theme::TEXT_PRIMARY),
            space::horizontal().width(Length::Fill),
            text(if shown < self.tracks.len() {
                format!("Scroll continuo · {shown} de {}", self.tracks.len())
            } else {
                format!("Mostrando todas ({})", self.tracks.len())
            })
            .size(12)
            .color(theme::TEXT_MUTED),
        ]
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
                                    theme::ACCENT_AMBER_LIGHT
                                } else {
                                    theme::TEXT_MUTED
                                }
                            ),
                            column![
                                text(truncate(&t.title, 44)).size(14),
                                text(format!(
                                    "{} · {}",
                                    truncate(&t.artist, 28),
                                    truncate(&t.album, 28)
                                ))
                                .size(12)
                                .color(theme::TEXT_SECONDARY),
                            ]
                            .width(Length::Fill)
                            .spacing(1),
                            container(text(t.format.to_uppercase()).size(10).color(fmt_color))
                                .padding([2, 8])
                                .style(theme::pill_container_style(fmt_color)),
                            text(
                                t.rg_track_gain_db
                                    .map(|g| format!("{g:+.1}"))
                                    .unwrap_or_else(|| "—".into())
                            )
                            .size(11)
                            .width(42)
                            .color(theme::TEXT_MUTED),
                            text(format_ms(t.duration_ms))
                                .size(13)
                                .width(46)
                                .color(theme::TEXT_SECONDARY),
                        ]
                        .spacing(10)
                        .align_y(Alignment::Center),
                    )
                    .padding([8, 12])
                    .width(Length::Fill)
                    .style(theme::row_button_style(playing))
                    .on_press(Message::PlayTrackFromList(idx)),
                    button(icon(Icon::PlayNext, 15.0, theme::TEXT_SECONDARY))
                        .padding(7)
                        .style(theme::ghost_icon_button_style)
                        .on_press(Message::PlayNextTrack(t.clone())),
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

        column![
            header,
            scrollable(list)
                .on_scroll(Message::TracksScrolled)
                .style(theme::clean_scrollable_style)
                .height(Length::Fill),
        ]
        .spacing(10)
        .height(Length::Fill)
        .into()
    }

    fn view_artists(&self) -> Element<'_, Message> {
        let mut left_list = column![].spacing(3);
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
            .size(22)
            .color(theme::TEXT_PRIMARY),
            space::horizontal().width(Length::Fill),
            button(
                row![
                    icon(Icon::Play, 14.0, theme::INK_ON_LIGHT),
                    text("Reproducir todo").size(13),
                ]
                .spacing(6)
                .align_y(Alignment::Center)
            )
            .padding([9, 18])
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
                                theme::ACCENT_AMBER_LIGHT
                            } else {
                                theme::TEXT_MUTED
                            }
                        ),
                        column![
                            text(truncate(&t.title, 42)).size(14),
                            text(truncate(&t.album, 36))
                                .size(11)
                                .color(theme::TEXT_MUTED),
                        ]
                        .width(Length::Fill),
                        text(t.format.to_uppercase())
                            .size(10)
                            .color(theme::TEXT_MUTED),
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

    /// Vista de Radio en vivo: Radio Browser (Colombia, Top Mundial, géneros) + SomaFM.
    fn view_radio(&self) -> Element<'_, Message> {
        let mut sub_cats = row![].spacing(6);
        for &(cat, label) in &RADIO_CATEGORIES[6..] {
            sub_cats = sub_cats.push(
                button(text(label).size(12))
                    .padding([6, 12])
                    .style(theme::toggle_pill_style(self.radio_category == cat))
                    .on_press(Message::SelectRadioCategory(cat)),
            );
        }

        let header = row![
            column![
                text("Radio en vivo").size(22).color(theme::TEXT_PRIMARY),
                text("Fuentes abiertas: Radio Browser API & SomaFM (sin anuncios)")
                    .size(12)
                    .color(theme::TEXT_SECONDARY),
            ]
            .spacing(2),
            space::horizontal().width(Length::Fill),
            sub_cats,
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
            .on_press(Message::ReloadRadio),
        ]
        .spacing(10)
        .align_y(Alignment::Center);

        let body: Element<'_, Message> = if self.radio_loading {
            container(
                text("Sintonizando emisoras…")
                    .size(15)
                    .color(theme::ACCENT_AMBER_LIGHT),
            )
            .padding(32)
            .into()
        } else if let Some(ref err) = self.radio_error {
            container(
                text(format!("Error cargando emisoras: {err}"))
                    .size(14)
                    .color(theme::ACCENT_CORAL),
            )
            .padding(24)
            .style(theme::bento_card_style)
            .into()
        } else {
            let mut grid = column![].spacing(12);
            for chunk in self.radio_stations.chunks(3) {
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
                                62.0,
                                12.0,
                            ),
                            column![
                                text(truncate(&st.name, 26))
                                    .size(14)
                                    .color(if playing {
                                        theme::ACCENT_AMBER_LIGHT
                                    } else {
                                        theme::TEXT_PRIMARY
                                    }),
                                text(truncate(&st.tags, 32))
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
                for _ in chunk.len()..3 {
                    r = r.push(space::horizontal().width(Length::FillPortion(1)));
                }
                grid = grid.push(r);
            }
            scrollable(grid)
                .style(theme::clean_scrollable_style)
                .height(Length::Fill)
                .into()
        };

        column![header, body]
            .spacing(14)
            .height(Length::Fill)
            .into()
    }

    /// Vista de Streaming abierto: Audius, HearThis.at y Archive.org (descubiertos en EclipseTV).
    fn view_streaming(&self) -> Element<'_, Message> {
        if let Some((album, tracks)) = &self.selected_archive {
            let back = button(
                row![
                    icon(Icon::ArrowLeft, 15.0, theme::TEXT_PRIMARY),
                    text("Volver a Archive.org").size(13),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([8, 14])
            .style(theme::toggle_pill_style(false))
            .on_press(Message::CloseArchiveAlbum);

            let key = format!("str:{}", album.id);
            let hero = container(
                row![
                    self.cover_element(
                        album.artwork_url.as_ref().map(|_| key.as_str()),
                        &album.title,
                        140.0,
                        16.0,
                    ),
                    column![
                        text("ARCHIVE.ORG · ÁLBUM / CONCIERTO")
                            .size(10)
                            .color(theme::ACCENT_EMERALD),
                        text(&album.title).size(24).color(theme::TEXT_PRIMARY),
                        text(&album.artist).size(15).color(theme::TEXT_SECONDARY),
                        text(format!("{} pistas MP3 disponibles", tracks.len()))
                            .size(12)
                            .color(theme::TEXT_MUTED),
                    ]
                    .spacing(6),
                ]
                .spacing(18)
                .align_y(Alignment::Center),
            )
            .padding(18)
            .width(Length::Fill)
            .style(theme::hero_card_style);

            let mut list = column![].spacing(4);
            for (i, t) in tracks.iter().enumerate() {
                list = list.push(
                    button(
                        row![
                            text(format!("{:>2}", i + 1))
                                .size(12)
                                .width(28)
                                .color(theme::TEXT_MUTED),
                            text(truncate(&t.title, 54)).size(14).width(Length::Fill),
                            text(t.duration_ms.map(format_ms).unwrap_or_else(|| "MP3".into()))
                                .size(12)
                                .color(theme::TEXT_SECONDARY),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    )
                    .padding([10, 14])
                    .width(Length::Fill)
                    .style(theme::row_button_style(false))
                    .on_press(Message::PlayArchiveTrack(t.clone())),
                );
            }
            return scrollable(column![back, hero, list].spacing(12))
                .style(theme::clean_scrollable_style)
                .height(Length::Fill)
                .into();
        }

        let sub_filters: Element<'_, Message> = match self.streaming_source {
            StreamingSource::Audius => {
                let mut r = row![].spacing(6);
                for g in AUDIUS_GENRES {
                    r = r.push(
                        button(text(g.label()).size(12))
                            .padding([6, 12])
                            .style(theme::toggle_pill_style(self.audius_genre == g))
                            .on_press(Message::SelectAudiusGenre(g)),
                    );
                }
                r.into()
            }
            StreamingSource::Archive => {
                let mut r = row![].spacing(6);
                for c in ARCHIVE_CATS {
                    r = r.push(
                        button(text(c.label()).size(12))
                            .padding([6, 12])
                            .style(theme::toggle_pill_style(self.archive_cat == c))
                            .on_press(Message::SelectArchiveCategory(c)),
                    );
                }
                r.into()
            }
            StreamingSource::HearThis => {
                text("Sets, mezclas y música independiente popular")
                    .size(12)
                    .color(theme::TEXT_MUTED)
                    .into()
            }
        };

        let header = row![
            column![
                text("Streaming abierto").size(22).color(theme::TEXT_PRIMARY),
                text("Audius · HearThis.at · Internet Archive (reproducido vía DSP/EQ Ainsuca)")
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

        let body: Element<'_, Message> = if self.streaming_loading || self.archive_loading {
            container(
                text("Cargando catálogo de streaming…")
                    .size(15)
                    .color(theme::ACCENT_EMERALD),
            )
            .padding(32)
            .into()
        } else if let Some(ref err) = self.streaming_error {
            container(
                text(format!("Error cargando streaming: {err}"))
                    .size(14)
                    .color(theme::ACCENT_CORAL),
            )
            .padding(24)
            .style(theme::bento_card_style)
            .into()
        } else {
            let mut grid = column![].spacing(14);
            for chunk in self.streaming_items.chunks(4) {
                let mut r = row![].spacing(14);
                for it in chunk {
                    let key = format!("str:{}", it.id);
                    let badge_color = match it.kind {
                        StreamingKind::Album => theme::ACCENT_EMERALD,
                        StreamingKind::Track => theme::ACCENT_AMBER,
                    };
                    let badge_txt = match it.kind {
                        StreamingKind::Album => "ÁLBUM",
                        StreamingKind::Track => "STREAM",
                    };
                    let card = button(
                        column![
                            container(self.cover_element(
                                it.artwork_url.as_ref().map(|_| key.as_str()),
                                &it.title,
                                182.0,
                                14.0,
                            ))
                            .width(Length::Fill)
                            .center_x(Length::Fill),
                            text(truncate(&it.title, 24))
                                .size(13)
                                .color(theme::TEXT_PRIMARY),
                            text(truncate(&it.artist, 24))
                                .size(11)
                                .color(theme::TEXT_SECONDARY),
                            row![
                                container(text(badge_txt).size(9).color(badge_color))
                                    .padding([2, 7])
                                    .style(theme::pill_container_style(badge_color)),
                                text(
                                    it.duration_ms
                                        .map(format_ms)
                                        .unwrap_or_else(|| truncate(&it.meta, 18))
                                )
                                .size(10)
                                .color(theme::TEXT_MUTED),
                            ]
                            .spacing(6)
                            .align_y(Alignment::Center),
                        ]
                        .spacing(5),
                    )
                    .padding(10)
                    .width(Length::FillPortion(1))
                    .style(theme::media_card_button_style)
                    .on_press(Message::OpenStreamingItem(it.clone()));
                    r = r.push(card);
                }
                for _ in chunk.len()..4 {
                    r = r.push(space::horizontal().width(Length::FillPortion(1)));
                }
                grid = grid.push(r);
            }
            scrollable(grid)
                .style(theme::clean_scrollable_style)
                .height(Length::Fill)
                .into()
        };

        column![header, sub_filters, body]
            .spacing(12)
            .height(Length::Fill)
            .into()
    }

    fn view_queue(&self) -> Element<'_, Message> {
        let header = row![
            text(format!("Cola de reproducción ({})", self.queue.len()))
                .size(22)
                .color(theme::TEXT_PRIMARY),
            space::horizontal().width(Length::Fill),
            button(
                row![icon(Icon::Undo, 14.0, theme::TEXT_SECONDARY), text("Deshacer").size(12)]
                    .spacing(5)
                    .align_y(Alignment::Center)
            )
            .padding([7, 12])
            .style(theme::toggle_pill_style(false))
            .on_press(Message::UndoQueue),
            button(
                row![icon(Icon::Redo, 14.0, theme::TEXT_SECONDARY), text("Rehacer").size(12)]
                    .spacing(5)
                    .align_y(Alignment::Center)
            )
            .padding([7, 12])
            .style(theme::toggle_pill_style(false))
            .on_press(Message::RedoQueue),
            button(
                row![icon(Icon::Trash, 14.0, theme::ACCENT_CORAL), text("Vaciar").size(12)]
                    .spacing(5)
                    .align_y(Alignment::Center)
            )
            .padding([7, 12])
            .style(theme::toggle_pill_style(false))
            .on_press(Message::ClearQueue),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        let ordered = self.queue.ordered_items();
        if ordered.is_empty() {
            return column![
                header,
                container(
                    text("La cola está vacía. Elige un álbum o una canción para empezar.")
                        .size(15)
                        .color(theme::TEXT_MUTED)
                )
                .padding(40)
            ]
            .spacing(12)
            .into();
        }

        let current_path = self.queue.current().map(|t| t.path.as_str());
        let mut list = column![].spacing(4);
        for (i, t) in ordered.iter().enumerate() {
            let playing = current_path == Some(t.path.as_str());
            list = list.push(
                row![
                    button(
                        row![
                            text(format!("{:>2}", i + 1))
                                .size(12)
                                .width(28)
                                .color(if playing {
                                    theme::ACCENT_AMBER_LIGHT
                                } else {
                                    theme::TEXT_MUTED
                                }),
                            text(format!("{} — {}", t.artist, t.title))
                                .size(13)
                                .width(Length::Fill),
                            text(format_ms(t.duration_ms))
                                .size(12)
                                .color(theme::TEXT_SECONDARY),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    )
                    .padding([8, 12])
                    .width(Length::Fill)
                    .style(theme::row_button_style(playing))
                    .on_press(Message::JumpQueue(i)),
                    button(icon(Icon::ArrowUp, 14.0, theme::TEXT_SECONDARY))
                        .padding(6)
                        .style(theme::ghost_icon_button_style)
                        .on_press(Message::MoveQueueUp(i)),
                    button(icon(Icon::ArrowDown, 14.0, theme::TEXT_SECONDARY))
                        .padding(6)
                        .style(theme::ghost_icon_button_style)
                        .on_press(Message::MoveQueueDown(i)),
                    button(icon(Icon::Close, 14.0, theme::TEXT_MUTED))
                        .padding(6)
                        .style(theme::ghost_icon_button_style)
                        .on_press(Message::RemoveQueue(i)),
                ]
                .spacing(4)
                .align_y(Alignment::Center),
            );
        }

        column![
            header,
            scrollable(list)
                .style(theme::clean_scrollable_style)
                .height(Length::Fill),
        ]
        .spacing(12)
        .height(Length::Fill)
        .into()
    }

    fn view_eq(&self) -> Element<'_, Message> {
        let mut presets = row![text("Presets:").size(13).color(theme::TEXT_SECONDARY)].spacing(8);
        for (i, p) in EQ_PRESETS.iter().enumerate() {
            presets = presets.push(
                button(text(p.name).size(13))
                    .padding([7, 14])
                    .style(theme::filter_pill_style(self.eq_preset_name == p.name))
                    .on_press(Message::ApplyEqPreset(i)),
            );
        }

        let mut rows_eq = column![].spacing(14);
        for start in [0usize, 5usize] {
            let mut r = row![].spacing(14);
            for i in start..(start + 5) {
                let g = self.eq_gains[i];
                r = r.push(
                    container(
                        column![
                            row![
                                text(format!("{} Hz", EQ_LABELS[i]))
                                    .size(13)
                                    .color(theme::TEXT_PRIMARY),
                                space::horizontal().width(Length::Fill),
                                text(format!("{g:+.1} dB"))
                                    .size(12)
                                    .color(theme::ACCENT_AMBER_LIGHT),
                            ],
                            slider(-12.0..=12.0, g, move |v| Message::EqBandChanged(i, v))
                                .step(0.5_f32)
                                .style(theme::amber_slider_style),
                        ]
                        .spacing(8),
                    )
                    .padding(14)
                    .width(Length::FillPortion(1))
                    .style(theme::bento_card_style),
                );
            }
            rows_eq = rows_eq.push(r);
        }

        let rg_card = container(
            row![
                column![
                    text("ReplayGain 2.0 (EBU R128)")
                        .size(15)
                        .color(theme::TEXT_PRIMARY),
                    text("Normaliza automáticamente el volumen percibido (-18 LUFS) con protección anti-clipping. Aplica a archivos locales.")
                        .size(12)
                        .color(theme::TEXT_SECONDARY),
                ]
                .spacing(3)
                .width(Length::Fill),
                button(text(if self.rg_enabled { "Activado" } else { "Desactivado" }).size(13))
                    .padding([8, 16])
                    .style(theme::toggle_pill_style(self.rg_enabled))
                    .on_press(Message::ToggleReplayGain),
                column![
                    text(format!("Preamp {:+.1} dB", self.preamp_db))
                        .size(12)
                        .color(theme::TEXT_SECONDARY),
                    slider(-12.0..=12.0, self.preamp_db, Message::PreampChanged)
                        .step(0.5_f32)
                        .width(160)
                        .style(theme::amber_slider_style),
                ]
                .spacing(4),
            ]
            .spacing(16)
            .align_y(Alignment::Center),
        )
        .padding(18)
        .width(Length::Fill)
        .style(theme::bento_card_style);

        column![
            text("Ecualizador de 10 bandas")
                .size(22)
                .color(theme::TEXT_PRIMARY),
            presets,
            rows_eq,
            rg_card,
        ]
        .spacing(16)
        .into()
    }

    fn view_duplicates(&self) -> Element<'_, Message> {
        let Some(report) = &self.duplicates else {
            return container(
                text("Analizando duplicados…")
                    .size(15)
                    .color(theme::TEXT_MUTED),
            )
            .padding(24)
            .into();
        };
        let mb = report.total_reclaimable_bytes as f64 / 1_048_576.0;
        let header = row![
            column![
                row![
                    icon(Icon::Duplicates, 20.0, theme::ACCENT_AMBER_LIGHT),
                    text("Duplicados detectados (solo lectura)")
                        .size(22)
                        .color(theme::TEXT_PRIMARY),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
                text(format!(
                    "{} grupos · {} archivos redundantes · {:.1} MiB ({:.2} GiB) recuperables",
                    report.duplicate_group_count,
                    report.redundant_file_count,
                    mb,
                    mb / 1024.0
                ))
                .size(13)
                .color(theme::ACCENT_AMBER_LIGHT),
            ]
            .spacing(3),
            space::horizontal().width(Length::Fill),
            button(
                row![icon(Icon::Refresh, 14.0, theme::TEXT_PRIMARY), text("Recalcular").size(13)]
                    .spacing(6)
                    .align_y(Alignment::Center)
            )
            .padding([8, 14])
            .style(theme::toggle_pill_style(false))
            .on_press(Message::RefreshDuplicates),
        ]
        .align_y(Alignment::Center);

        let mut list = column![].spacing(10);
        for g in &report.groups {
            let mut inner = column![row![
                text(format!("{} — {}", g.artist, g.title))
                    .size(14)
                    .color(theme::TEXT_PRIMARY)
                    .width(Length::Fill),
                text(format!(
                    "{:.1} MiB recuperables",
                    g.reclaimable_bytes as f64 / 1_048_576.0
                ))
                .size(12)
                .color(theme::ACCENT_AMBER_LIGHT),
            ]]
            .spacing(6);

            for t in &g.tracks {
                let keep = t.path == g.recommended_keep_path;
                let badge_color = if keep {
                    theme::ACCENT_EMERALD
                } else {
                    theme::TEXT_MUTED
                };
                inner = inner.push(
                    row![
                        container(
                            text(if keep { "CONSERVAR" } else { "REDUND." })
                                .size(10)
                                .color(badge_color)
                        )
                        .padding([2, 8])
                        .style(theme::pill_container_style(badge_color)),
                        text(format!(
                            "{} · {}kbps · {:.1} MiB{}",
                            t.format.to_uppercase(),
                            t.bitrate_kbps.unwrap_or(0),
                            t.file_size as f64 / 1_048_576.0,
                            if t.mood_path.is_some() { " · mood" } else { "" }
                        ))
                        .size(12)
                        .color(theme::TEXT_SECONDARY),
                        text(truncate(&t.path, 68))
                            .size(11)
                            .color(theme::TEXT_MUTED)
                            .width(Length::Fill),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                );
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
            text("Ainsuca nunca borra archivos automáticamente. Revisa las rutas antes de limpiar copias redundantes.")
                .size(12)
                .color(theme::TEXT_MUTED),
            scrollable(list)
                .style(theme::clean_scrollable_style)
                .height(Length::Fill),
        ]
        .spacing(10)
        .height(Length::Fill)
        .into()
    }

    fn view_settings(&self) -> Element<'_, Message> {
        let gb = self.stats.total_size_bytes as f64 / 1_073_741_824.0;
        let stat_card = |label: &'static str, value: String, accent: iced::Color| {
            container(
                column![
                    text(label).size(12).color(theme::TEXT_SECONDARY),
                    text(value).size(22).color(accent),
                ]
                .spacing(4),
            )
            .padding(16)
            .width(Length::FillPortion(1))
            .style(theme::bento_card_style)
        };

        let kpis = row![
            stat_card("Pistas", self.stats.total_tracks.to_string(), theme::TEXT_PRIMARY),
            stat_card("Álbumes", self.stats.total_albums.to_string(), theme::ACCENT_AMBER_LIGHT),
            stat_card("Tamaño", format!("{gb:.2} GiB"), theme::TEXT_PRIMARY),
            stat_card("Moodbars", self.stats.with_moodbar.to_string(), theme::ACCENT_EMERALD),
            stat_card(
                "ReplayGain",
                format!("{}/{}", self.stats.with_replaygain, self.stats.total_tracks),
                theme::ACCENT_AMBER,
            ),
        ]
        .spacing(12);

        let scan_card = container(
            column![
                text("Carpeta de música local")
                    .size(15)
                    .color(theme::TEXT_PRIMARY),
                row![
                    text_input("/ruta/a/tu/musica", &self.scan_path_input)
                        .on_input(Message::ScanPathChanged)
                        .padding([10, 14])
                        .size(14)
                        .width(Length::Fill)
                        .style(theme::search_input_style),
                    button(
                        text(if self.scanning {
                            "Escaneando…"
                        } else {
                            "Escanear ahora"
                        })
                        .size(14)
                    )
                    .padding([10, 20])
                    .style(theme::hero_cta_button_style)
                    .on_press(Message::StartScan),
                ]
                .spacing(10),
                text(format!("Base de datos SQLite: {}", self.db_path.display()))
                    .size(11)
                    .color(theme::TEXT_MUTED),
            ]
            .spacing(10),
        )
        .padding(18)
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
                        text("Análisis masivo EBU R128 / ReplayGain 2.0")
                            .size(15)
                            .color(theme::TEXT_PRIMARY),
                        text("Guarda automáticamente en SQLite cada 25 pistas: puedes pausar cuando quieras sin perder el progreso.")
                            .size(12)
                            .color(theme::TEXT_SECONDARY),
                    ]
                    .spacing(3)
                    .width(Length::Fill),
                    if self.rg_running {
                        button(text("Pausar / Guardar").size(13))
                            .padding([9, 18])
                            .style(theme::toggle_pill_style(true))
                            .on_press(Message::CancelReplayGain)
                    } else {
                        button(text("Analizar pendientes").size(13))
                            .padding([9, 18])
                            .style(theme::hero_cta_button_style)
                            .on_press(Message::StartReplayGain)
                    },
                ]
                .align_y(Alignment::Center)
                .spacing(12),
                iced::widget::progress_bar(0.0..=1.0, rg_progress_ratio),
                text(if self.rg_running {
                    format!(
                        "Procesando {}/{} — guardadas en esta sesión: {}",
                        self.rg_done, self.rg_total, self.rg_saved
                    )
                } else {
                    format!(
                        "Completado: {}/{} pistas ({:.1}%)",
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
        .padding(18)
        .width(Length::Fill)
        .style(theme::bento_card_style);

        column![
            text("Biblioteca y ajustes")
                .size(22)
                .color(theme::TEXT_PRIMARY),
            kpis,
            scan_card,
            rg_card,
            text(format!("Estado: {}", self.toast))
                .size(12)
                .color(theme::TEXT_SECONDARY),
        ]
        .spacing(16)
        .into()
    }

    fn view_floating_player(&self) -> Element<'_, Message> {
        let left: Element<'_, Message> = if let Some(meta) = &self.now_playing {
            let badge_color = if meta.is_live {
                theme::ACCENT_CORAL
            } else if meta.is_remote {
                theme::ACCENT_EMERALD
            } else {
                theme::ACCENT_AMBER_LIGHT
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
                    container(text(&meta.badge).size(9).color(badge_color))
                        .padding([2, 7])
                        .style(theme::pill_container_style(badge_color)),
                ]
                .spacing(2),
            ]
            .spacing(12)
            .align_y(Alignment::Center)
            .width(Length::FillPortion(3))
            .into()
        } else {
            row![
                canvas(PlaceholderCover::from_label("A", 12.0))
                    .width(58)
                    .height(58),
                column![
                    text("Ainsuca listo")
                        .size(14)
                        .color(theme::TEXT_SECONDARY),
                    text(truncate(&self.toast, 28))
                        .size(11)
                        .color(theme::TEXT_MUTED),
                ]
                .spacing(2),
            ]
            .spacing(12)
            .align_y(Alignment::Center)
            .width(Length::FillPortion(3))
            .into()
        };

        let is_playing = self.snap.state == PlaybackState::Playing;
        let repeat_icon = match self.queue.repeat_mode() {
            RepeatMode::One => Icon::RepeatOne,
            _ => Icon::Repeat,
        };
        let shuffle_active = self.queue.is_shuffle();
        let repeat_active = self.queue.repeat_mode() != RepeatMode::Off;

        let controls = row![
            button(icon(
                Icon::Shuffle,
                16.0,
                if shuffle_active {
                    theme::ACCENT_AMBER_LIGHT
                } else {
                    theme::TEXT_SECONDARY
                }
            ))
            .padding(8)
            .style(theme::ghost_icon_button_style)
            .on_press(Message::ToggleShuffle),
            button(icon(Icon::Prev, 18.0, theme::TEXT_PRIMARY))
                .padding(8)
                .style(theme::ghost_icon_button_style)
                .on_press(Message::PrevTrack),
            button(icon(
                if is_playing { Icon::Pause } else { Icon::Play },
                18.0,
                theme::INK_ON_LIGHT
            ))
            .width(42)
            .height(42)
            .style(theme::play_circle_style)
            .on_press(Message::TogglePlayPause),
            button(icon(Icon::Next, 18.0, theme::TEXT_PRIMARY))
                .padding(8)
                .style(theme::ghost_icon_button_style)
                .on_press(Message::NextTrack),
            button(icon(
                repeat_icon,
                16.0,
                if repeat_active {
                    theme::ACCENT_AMBER_LIGHT
                } else {
                    theme::TEXT_SECONDARY
                }
            ))
            .padding(8)
            .style(theme::ghost_icon_button_style)
            .on_press(Message::CycleRepeat),
        ]
        .spacing(10)
        .align_y(Alignment::Center);

        let dur_ms = self.snap.duration_ms.unwrap_or(0);
        let progress = if dur_ms > 0 {
            self.snap.position_ms as f32 / dur_ms as f32
        } else {
            0.0
        };
        let mood_bar = canvas(MoodbarSeekBar {
            mood: self.current_mood.as_ref(),
            progress,
            is_live: self.snap.is_live,
            pulse_phase: self.pulse_phase,
            playing: is_playing,
            on_seek: Box::new(Message::SeekRatio),
        })
        .width(Length::Fill)
        .height(24);

        let left_time = if self.snap.is_live {
            "LIVE".into()
        } else {
            format_ms(self.snap.position_ms)
        };
        let right_time = if self.snap.is_live {
            "∞".into()
        } else {
            format_ms(dur_ms)
        };

        let seek_row = row![
            text(left_time)
                .size(11)
                .color(if self.snap.is_live {
                    theme::ACCENT_CORAL
                } else {
                    theme::TEXT_SECONDARY
                })
                .width(38),
            mood_bar,
            text(right_time)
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
            button(icon(
                Icon::Queue,
                16.0,
                if self.page == Page::Queue {
                    theme::ACCENT_AMBER_LIGHT
                } else {
                    theme::TEXT_SECONDARY
                }
            ))
            .padding(8)
            .style(theme::ghost_icon_button_style)
            .on_press(Message::Navigate(Page::Queue)),
            button(icon(
                Icon::Eq,
                16.0,
                if self.page == Page::Eq {
                    theme::ACCENT_AMBER_LIGHT
                } else {
                    theme::TEXT_SECONDARY
                }
            ))
            .padding(8)
            .style(theme::ghost_icon_button_style)
            .on_press(Message::Navigate(Page::Eq)),
            button(icon(
                if self.muted {
                    Icon::VolumeMute
                } else {
                    Icon::VolumeHigh
                },
                17.0,
                theme::TEXT_PRIMARY
            ))
            .padding(8)
            .style(theme::ghost_icon_button_style)
            .on_press(Message::ToggleMute),
            slider(0.0..=1.2, self.volume, Message::VolumeChanged)
                .step(0.02_f32)
                .width(102)
                .style(theme::amber_slider_style),
            text(format!("{:>3}%", (self.volume * 100.0).round() as i32))
                .size(11)
                .color(theme::TEXT_SECONDARY)
                .width(34),
        ]
        .spacing(4)
        .align_y(Alignment::Center)
        .width(Length::FillPortion(3));

        container(
            row![left, center, right]
                .spacing(16)
                .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .height(92)
        .padding([12, 20])
        .style(theme::floating_player_style)
        .into()
    }
}

fn main() -> iced::Result {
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
            min_size: Some(Size::new(980.0, 640.0)),
            ..Default::default()
        })
        .run()
}
