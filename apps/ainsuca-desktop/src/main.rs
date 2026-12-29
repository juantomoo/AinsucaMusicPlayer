mod covers;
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
use ainsuca_queue::{PlayQueue, RepeatMode};
use iced::widget::{
    button, canvas, column, container, image as img_widget, row, scrollable, slider, space, text,
    text_input,
};
use iced::{Alignment, ContentFit, Element, Length, Size, Subscription, Task, keyboard, time, window};

use covers::CoverCache;
use widgets::{AinsucaLogo, MoodbarSeekBar, PlaceholderCover};

const EQ_LABELS: [&str; EQ_BAND_COUNT] = [
    "31", "62", "125", "250", "500", "1k", "2k", "4k", "8k", "16k",
];

const ALBUMS_PER_PAGE: usize = 36;
const TRACKS_VIEW_LIMIT: usize = 400;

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
    Albums,
    Tracks,
    Artists,
    Queue,
    Eq,
    Duplicates,
    Settings,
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
}

#[derive(Debug, Clone)]
enum Message {
    Tick,
    Navigate(Page),
    SearchChanged(String),
    AlbumPage(isize),
    OpenAlbum { album: String, artist: String },
    CloseAlbum,
    PlayAlbum,
    EnqueueAlbum,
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

    page: Page,
    search_query: String,
    search_id: iced::widget::Id,
    stats: LibraryStats,

    albums: Vec<AlbumSummary>,
    album_page: usize,
    selected_album: Option<(AlbumSummary, Vec<Track>)>,

    tracks: Vec<Track>,

    artists: Vec<ArtistSummary>,
    selected_artist: Option<String>,
    artist_tracks: Vec<Track>,

    duplicates: Option<DuplicateReport>,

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
            page: if stats.total_tracks > 0 {
                Page::Albums
            } else {
                Page::Settings
            },
            search_query: String::new(),
            search_id: iced::widget::Id::unique(),
            stats,
            albums: Vec::new(),
            album_page: 0,
            selected_album: None,
            tracks: Vec::new(),
            artists: Vec::new(),
            selected_artist: None,
            artist_tracks: Vec::new(),
            duplicates: None,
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
            toast: "Bienvenido a Ainsuca".into(),
        };

        app.reload_library_views();
        app.request_visible_album_covers();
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
            let max_page = self.total_album_pages().saturating_sub(1);
            if self.album_page > max_page {
                self.album_page = 0;
            }
        }
        self.tracks = if q.is_empty() {
            self.db.list_tracks(Some(TRACKS_VIEW_LIMIT)).unwrap_or_default()
        } else {
            self.db.search(q, TRACKS_VIEW_LIMIT).unwrap_or_default()
        };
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

    fn total_album_pages(&self) -> usize {
        if self.albums.is_empty() {
            1
        } else {
            self.albums.len().div_ceil(ALBUMS_PER_PAGE)
        }
    }

    fn visible_albums(&self) -> &[AlbumSummary] {
        let start = self.album_page * ALBUMS_PER_PAGE;
        let end = (start + ALBUMS_PER_PAGE).min(self.albums.len());
        if start >= self.albums.len() {
            &[]
        } else {
            &self.albums[start..end]
        }
    }

    fn album_cover_key(a: &AlbumSummary) -> String {
        format!("alb:{}::{}", a.artist, a.album)
    }

    fn request_visible_album_covers(&mut self) {
        let start = self.album_page * ALBUMS_PER_PAGE;
        let end = (start + ALBUMS_PER_PAGE).min(self.albums.len());
        if start >= self.albums.len() {
            return;
        }
        for a in &self.albums[start..end] {
            if a.has_embedded_cover || a.cover_path.is_some() {
                self.covers.request(
                    Self::album_cover_key(a),
                    PathBuf::from(&a.representative_path),
                    a.cover_path.clone(),
                );
            }
        }
    }

    fn request_track_cover(&mut self, t: &Track) {
        let key = format!("alb:{}::{}", t.artist, t.album);
        self.covers.request(key, PathBuf::from(&t.path), t.cover_path.clone());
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
                        format!("ReplayGain pausado: {saved} pistas guardadas en SQLite")
                    } else {
                        format!("ReplayGain listo: {saved}/{total} guardadas ({errors} omitidas)")
                    };
                }
            }
        }
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Tick => {
                self.snap = self.engine.snapshot();
                if self.snap.auto_transitions > self.last_transitions {
                    let delta = self.snap.auto_transitions - self.last_transitions;
                    self.last_transitions = self.snap.auto_transitions;
                    for _ in 0..delta {
                        if let Some(t) = self.queue.advance().cloned() {
                            let _ = self.db.increment_play_count(t.id);
                            self.request_track_cover(&t);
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
                if page == Page::Duplicates && self.duplicates.is_none() {
                    let all = self.db.list_tracks(None).unwrap_or_default();
                    self.duplicates = Some(find_duplicates(all));
                }
                if page == Page::Albums {
                    self.request_visible_album_covers();
                }
            }
            Message::SearchChanged(q) => {
                self.search_query = q;
                self.album_page = 0;
                self.selected_album = None;
                self.reload_library_views();
            }
            Message::AlbumPage(delta) => {
                let total = self.total_album_pages() as isize;
                self.album_page = ((self.album_page as isize + delta).clamp(0, total - 1)) as usize;
                self.request_visible_album_covers();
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
                    self.covers.request(
                        Self::album_cover_key(&summary),
                        PathBuf::from(&summary.representative_path),
                        summary.cover_path.clone(),
                    );
                    self.selected_album = Some((summary, tracks));
                }
            }
            Message::CloseAlbum => {
                self.selected_album = None;
            }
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
                    } else if let Some(first) = self.tracks.first().cloned() {
                        self.play_collection(self.tracks.clone(), 0);
                        let _ = first;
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
                if let Some(dur) = self.snap.duration_ms {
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
            Message::ScanPathChanged(p) => {
                self.scan_path_input = p;
            }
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

    fn cover_element(&self, key: &str, label: &str, size: f32) -> Element<'_, Message> {
        if let Some(handle) = self.covers.get(key) {
            img_widget(handle.clone())
                .width(size)
                .height(size)
                .content_fit(ContentFit::Cover)
                .into()
        } else {
            canvas(PlaceholderCover::from_label(label))
                .width(size)
                .height(size)
                .into()
        }
    }

    fn view(&self) -> Element<'_, Message> {
        let sidebar = self.view_sidebar();
        let top_bar = self.view_top_bar();
        let content = match self.page {
            Page::Albums => self.view_albums(),
            Page::Tracks => self.view_tracks(),
            Page::Artists => self.view_artists(),
            Page::Queue => self.view_queue(),
            Page::Eq => self.view_eq(),
            Page::Duplicates => self.view_duplicates(),
            Page::Settings => self.view_settings(),
        };

        let main_col = column![
            top_bar,
            container(content)
                .width(Length::Fill)
                .height(Length::Fill)
                .padding([12, 20]),
        ]
        .width(Length::Fill)
        .height(Length::Fill);

        let body = row![sidebar, main_col]
            .width(Length::Fill)
            .height(Length::Fill);

        let player_bar = self.view_player_bar();

        column![body, player_bar]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    fn view_sidebar(&self) -> Element<'_, Message> {
        let brand = row![
            canvas(AinsucaLogo).width(38).height(38),
            column![
                text("Ainsuca").size(20).color(theme::TEXT_PRIMARY),
                text("el canto del ave")
                    .size(11)
                    .color(theme::ACCENT_GOLD),
            ]
            .spacing(1),
        ]
        .spacing(12)
        .align_y(Alignment::Center);

        let nav_item = |label: &'static str, page: Page| {
            button(
                text(label)
                    .size(14)
                    .width(Length::Fill),
            )
            .padding([10, 14])
            .width(Length::Fill)
            .style(theme::nav_button_style(self.page == page))
            .on_press(Message::Navigate(page))
        };

        let rg_chip = if self.rg_running {
            container(
                text(format!("ReplayGain {}/{}", self.rg_done, self.rg_total))
                    .size(11)
                    .color(theme::ACCENT_TEAL),
            )
            .padding([6, 10])
            .style(theme::pill_style(theme::ACCENT_TEAL))
        } else {
            container(
                text(format!(
                    "RG: {}/{}",
                    self.stats.with_replaygain, self.stats.total_tracks
                ))
                .size(11)
                .color(theme::TEXT_SECONDARY),
            )
            .padding([6, 10])
            .style(theme::card_style)
        };

        container(
            column![
                brand,
                space::vertical().height(16),
                nav_item("Álbumes", Page::Albums),
                nav_item("Canciones", Page::Tracks),
                nav_item("Artistas", Page::Artists),
                nav_item("Cola", Page::Queue),
                nav_item("Ecualizador", Page::Eq),
                nav_item("Duplicados", Page::Duplicates),
                nav_item("Biblioteca", Page::Settings),
                space::vertical().height(Length::Fill),
                rg_chip,
                text(format!("{} moodbars", self.stats.with_moodbar))
                    .size(11)
                    .color(theme::TEXT_MUTED),
            ]
            .spacing(6),
        )
        .width(216)
        .height(Length::Fill)
        .padding([18, 14])
        .style(theme::sidebar_style)
        .into()
    }

    fn view_top_bar(&self) -> Element<'_, Message> {
        let search = text_input("Buscar canciones, artistas o álbumes (FTS5 sin tildes)…", &self.search_query)
            .id(self.search_id.clone())
            .on_input(Message::SearchChanged)
            .padding([10, 14])
            .size(14)
            .width(Length::Fill)
            .style(theme::search_input_style);

        let gb = self.stats.total_size_bytes as f64 / 1_073_741_824.0;
        let badge = container(
            text(format!(
                "{} pistas · {} · {:.1} GiB",
                self.stats.total_tracks,
                format_hours(self.stats.total_duration_ms),
                gb
            ))
            .size(12)
            .color(theme::TEXT_SECONDARY),
        )
        .padding([8, 12])
        .style(theme::card_style);

        let scan_btn = button(
            text(if self.scanning { "Escaneando…" } else { "Actualizar" })
                .size(13),
        )
        .padding([9, 14])
        .style(theme::active_toggle_button_style(self.scanning))
        .on_press(Message::StartScan);

        container(
            row![search, badge, scan_btn]
                .spacing(12)
                .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding([14, 20])
        .into()
    }

    fn view_albums(&self) -> Element<'_, Message> {
        if let Some((album, tracks)) = &self.selected_album {
            let key = Self::album_cover_key(album);
            let header = row![
                button(text("← Volver").size(13))
                    .padding([7, 12])
                    .style(theme::ghost_button_style)
                    .on_press(Message::CloseAlbum),
                space::horizontal().width(Length::Fill),
            ];

            let hero = row![
                container(self.cover_element(&key, &album.album, 168.0))
                    .style(theme::card_style),
                column![
                    text(album.format.to_uppercase())
                        .size(11)
                        .color(theme::ACCENT_GOLD),
                    text(&album.album).size(28).color(theme::TEXT_PRIMARY),
                    text(&album.artist).size(16).color(theme::TEXT_SECONDARY),
                    text(format!(
                        "{}{} pistas · {}",
                        album
                            .year
                            .map(|y| format!("{y} · "))
                            .unwrap_or_default(),
                        album.track_count,
                        format_hours(album.duration_ms)
                    ))
                    .size(13)
                    .color(theme::TEXT_MUTED),
                    space::vertical().height(8),
                    row![
                        button(text("▶  Reproducir álbum").size(14))
                            .padding([10, 20])
                            .style(theme::primary_button_style)
                            .on_press(Message::PlayAlbum),
                        button(text("+ Añadir a cola").size(13))
                            .padding([10, 16])
                            .style(theme::active_toggle_button_style(false))
                            .on_press(Message::EnqueueAlbum),
                    ]
                    .spacing(10),
                ]
                .spacing(6),
            ]
            .spacing(22)
            .align_y(Alignment::Center);

            let current_path = self.queue.current().map(|t| t.path.as_str());
            let mut list = column![].spacing(4);
            for (i, t) in tracks.iter().enumerate() {
                let playing = current_path == Some(t.path.as_str());
                let row_btn = button(
                    row![
                        text(if playing {
                            "▶".to_string()
                        } else {
                            format!("{:>2}", t.track_number.unwrap_or((i + 1) as u32))
                        })
                        .size(13)
                        .width(30)
                        .color(if playing {
                            theme::ACCENT_GOLD
                        } else {
                            theme::TEXT_MUTED
                        }),
                        text(truncate(&t.title, 48))
                            .size(14)
                            .width(Length::Fill),
                        text(if t.mood_path.is_some() { "●" } else { "" })
                            .size(10)
                            .width(16)
                            .color(theme::ACCENT_TEAL),
                        text(
                            t.rg_track_gain_db
                                .map(|g| format!("{g:+.1} dB"))
                                .unwrap_or_default()
                        )
                        .size(11)
                        .width(62)
                        .color(theme::TEXT_MUTED),
                        text(format_ms(t.duration_ms))
                            .size(13)
                            .width(48)
                            .color(theme::TEXT_SECONDARY),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                )
                .padding([10, 12])
                .width(Length::Fill)
                .style(theme::row_button_style(playing))
                .on_press(Message::PlayTrack(t.clone()));

                list = list.push(
                    row![
                        row_btn,
                        button(text("+").size(14))
                            .padding([8, 10])
                            .style(theme::ghost_button_style)
                            .on_press(Message::EnqueueTrack(t.clone())),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                );
            }

            return scrollable(column![header, hero, space::vertical().height(10), list].spacing(14))
                .style(theme::clean_scrollable_style)
                .height(Length::Fill)
                .into();
        }

        let visible = self.visible_albums();
        let total_pages = self.total_album_pages();
        let header = row![
            text(format!("Álbumes ({})", self.albums.len()))
                .size(22)
                .color(theme::TEXT_PRIMARY),
            space::horizontal().width(Length::Fill),
            button(text("‹ Anterior").size(13))
                .padding([6, 12])
                .style(theme::ghost_button_style)
                .on_press(Message::AlbumPage(-1)),
            text(format!("Página {} / {}", self.album_page + 1, total_pages))
                .size(12)
                .color(theme::TEXT_SECONDARY),
            button(text("Siguiente ›").size(13))
                .padding([6, 12])
                .style(theme::ghost_button_style)
                .on_press(Message::AlbumPage(1)),
        ]
        .spacing(10)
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

        // Grilla limpia de 4 columnas (responsive visualmente en 1200 px+)
        let mut grid = column![].spacing(14);
        for chunk in visible.chunks(4) {
            let mut r = row![].spacing(14);
            for a in chunk {
                let key = Self::album_cover_key(a);
                let card = button(
                    column![
                        container(self.cover_element(&key, &a.album, 180.0))
                            .width(Length::Fill)
                            .center_x(Length::Fill),
                        text(truncate(&a.album, 24))
                            .size(14)
                            .color(theme::TEXT_PRIMARY),
                        text(truncate(&a.artist, 26))
                            .size(12)
                            .color(theme::TEXT_SECONDARY),
                        text(format!(
                            "{} pistas · {}",
                            a.track_count,
                            a.format.to_uppercase()
                        ))
                        .size(11)
                        .color(theme::TEXT_MUTED),
                    ]
                    .spacing(5),
                )
                .padding(12)
                .width(Length::FillPortion(1))
                .style(theme::card_button_style)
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

        column![
            header,
            scrollable(grid)
                .style(theme::clean_scrollable_style)
                .height(Length::Fill),
        ]
        .spacing(14)
        .height(Length::Fill)
        .into()
    }

    fn view_tracks(&self) -> Element<'_, Message> {
        let header = row![
            text(format!("Canciones ({})", self.tracks.len()))
                .size(22)
                .color(theme::TEXT_PRIMARY),
            space::horizontal().width(Length::Fill),
            text(if self.tracks.len() >= TRACKS_VIEW_LIMIT {
                "Mostrando primeras 400 (usa el buscador para filtrar)"
            } else {
                "Clic para reproducir · + para encolar"
            })
            .size(12)
            .color(theme::TEXT_MUTED),
        ]
        .align_y(Alignment::Center);

        let current_path = self.queue.current().map(|t| t.path.as_str());
        let mut list = column![].spacing(3);
        for (idx, t) in self.tracks.iter().enumerate() {
            let playing = current_path == Some(t.path.as_str());
            let fmt_color = if t.format == "flac" {
                theme::ACCENT_TEAL
            } else {
                theme::TEXT_MUTED
            };
            let track_btn = button(
                row![
                    text(if playing { "▶" } else { "♪" })
                        .size(12)
                        .width(20)
                        .color(if playing {
                            theme::ACCENT_GOLD
                        } else {
                            theme::TEXT_MUTED
                        }),
                    column![
                        text(truncate(&t.title, 42)).size(14),
                        text(format!(
                            "{}  ·  {}",
                            truncate(&t.artist, 28),
                            truncate(&t.album, 28)
                        ))
                        .size(12)
                        .color(theme::TEXT_SECONDARY),
                    ]
                    .width(Length::Fill)
                    .spacing(1),
                    text(if t.mood_path.is_some() { "●" } else { " " })
                        .size(10)
                        .width(14)
                        .color(theme::ACCENT_TEAL),
                    container(
                        text(t.format.to_uppercase())
                            .size(10)
                            .color(fmt_color)
                    )
                    .padding([3, 7])
                    .style(theme::pill_style(fmt_color)),
                    text(
                        t.rg_track_gain_db
                            .map(|g| format!("{g:+.1}"))
                            .unwrap_or_else(|| "--".into())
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
            .on_press(Message::PlayTrackFromList(idx));

            list = list.push(
                row![
                    track_btn,
                    button(text("»").size(14))
                        .padding([8, 8])
                        .style(theme::ghost_button_style)
                        .on_press(Message::PlayNextTrack(t.clone())),
                    button(text("+").size(14))
                        .padding([8, 8])
                        .style(theme::ghost_button_style)
                        .on_press(Message::EnqueueTrack(t.clone())),
                ]
                .spacing(2)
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

    fn view_artists(&self) -> Element<'_, Message> {
        let mut left_list = column![].spacing(4);
        for a in self.artists.iter().take(300) {
            let active = self.selected_artist.as_deref() == Some(a.artist.as_str());
            left_list = left_list.push(
                button(
                    row![
                        text(truncate(&a.artist, 22))
                            .size(13)
                            .width(Length::Fill),
                        text(format!("{}", a.track_count))
                            .size(11)
                            .color(theme::TEXT_MUTED),
                    ]
                    .align_y(Alignment::Center),
                )
                .padding([8, 10])
                .width(Length::Fill)
                .style(theme::nav_button_style(active))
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
            button(text("▶ Reproducir todo").size(13))
                .padding([8, 16])
                .style(theme::primary_button_style)
                .on_press(Message::PlayArtistAll),
        ]
        .align_y(Alignment::Center);

        let current_path = self.queue.current().map(|t| t.path.as_str());
        let mut right_list = column![].spacing(4);
        for (idx, t) in self.artist_tracks.iter().enumerate() {
            let playing = current_path == Some(t.path.as_str());
            right_list = right_list.push(
                button(
                    row![
                        text(if playing { "▶" } else { "♪" })
                            .size(12)
                            .width(18)
                            .color(if playing {
                                theme::ACCENT_GOLD
                            } else {
                                theme::TEXT_MUTED
                            }),
                        column![
                            text(truncate(&t.title, 40)).size(14),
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
                .on_press(Message::PlayTrack(self.artist_tracks[idx].clone())),
            );
        }

        row![
            container(
                scrollable(left_list)
                    .style(theme::clean_scrollable_style)
                    .height(Length::Fill)
            )
            .width(240)
            .height(Length::Fill)
            .padding(8)
            .style(theme::card_style),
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

    fn view_queue(&self) -> Element<'_, Message> {
        let header = row![
            text(format!("Cola de reproducción ({})", self.queue.len()))
                .size(22)
                .color(theme::TEXT_PRIMARY),
            space::horizontal().width(Length::Fill),
            button(text("Deshacer").size(12))
                .padding([7, 12])
                .style(theme::ghost_button_style)
                .on_press(Message::UndoQueue),
            button(text("Rehacer").size(12))
                .padding([7, 12])
                .style(theme::ghost_button_style)
                .on_press(Message::RedoQueue),
            button(text("Vaciar").size(12))
                .padding([7, 12])
                .style(theme::ghost_button_style)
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
        for (i, t) in ordered.iter().take(250).enumerate() {
            let playing = current_path == Some(t.path.as_str());
            list = list.push(
                row![
                    button(
                        row![
                            text(if playing {
                                "▶".to_string()
                            } else {
                                format!("{:>2}", i + 1)
                            })
                            .size(12)
                            .width(28)
                            .color(if playing {
                                theme::ACCENT_GOLD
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
                    button(text("↑").size(12))
                        .padding([6, 8])
                        .style(theme::ghost_button_style)
                        .on_press(Message::MoveQueueUp(i)),
                    button(text("↓").size(12))
                        .padding([6, 8])
                        .style(theme::ghost_button_style)
                        .on_press(Message::MoveQueueDown(i)),
                    button(text("×").size(13))
                        .padding([6, 8])
                        .style(theme::ghost_button_style)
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
                    .style(theme::active_toggle_button_style(self.eq_preset_name == p.name))
                    .on_press(Message::ApplyEqPreset(i)),
            );
        }

        // Organizar 10 bandas en 2 filas de 5 para que quepan holgadas y cómodas con sliders horizontales.
        let mut rows_eq = column![].spacing(18);
        for start in [0usize, 5usize] {
            let mut r = row![].spacing(16);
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
                                    .color(theme::ACCENT_GOLD),
                            ],
                            slider(-12.0..=12.0, g, move |v| Message::EqBandChanged(i, v))
                                .step(0.5_f32)
                                .style(theme::gold_slider_style),
                        ]
                        .spacing(8),
                    )
                    .padding(14)
                    .width(Length::FillPortion(1))
                    .style(theme::card_style),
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
                    text("Normaliza automáticamente el volumen percibido entre canciones (-18 LUFS) con limitador anti-clipping.")
                        .size(12)
                        .color(theme::TEXT_SECONDARY),
                ]
                .spacing(3)
                .width(Length::Fill),
                button(
                    text(if self.rg_enabled { "Activado" } else { "Desactivado" }).size(13)
                )
                .padding([8, 16])
                .style(theme::active_toggle_button_style(self.rg_enabled))
                .on_press(Message::ToggleReplayGain),
                column![
                    text(format!("Preamp {:+.1} dB", self.preamp_db))
                        .size(12)
                        .color(theme::TEXT_SECONDARY),
                    slider(-12.0..=12.0, self.preamp_db, Message::PreampChanged)
                        .step(0.5_f32)
                        .width(160)
                        .style(theme::gold_slider_style),
                ]
                .spacing(4),
            ]
            .spacing(16)
            .align_y(Alignment::Center),
        )
        .padding(18)
        .width(Length::Fill)
        .style(theme::card_style);

        column![
            text("Ecualizador de 10 bandas").size(22).color(theme::TEXT_PRIMARY),
            presets,
            rows_eq,
            rg_card,
        ]
        .spacing(18)
        .into()
    }

    fn view_duplicates(&self) -> Element<'_, Message> {
        let Some(report) = &self.duplicates else {
            return container(
                text("Analizando duplicados…").size(15).color(theme::TEXT_MUTED),
            )
            .padding(24)
            .into();
        };
        let mb = report.total_reclaimable_bytes as f64 / 1_048_576.0;
        let header = row![
            column![
                text("Duplicados detectados (solo lectura)")
                    .size(22)
                    .color(theme::TEXT_PRIMARY),
                text(format!(
                    "{} grupos · {} archivos redundantes · {:.1} MiB ({:.2} GiB) recuperables",
                    report.duplicate_group_count,
                    report.redundant_file_count,
                    mb,
                    mb / 1024.0
                ))
                .size(13)
                .color(theme::ACCENT_GOLD),
            ]
            .spacing(3),
            space::horizontal().width(Length::Fill),
            button(text("Recalcular").size(13))
                .padding([8, 14])
                .style(theme::active_toggle_button_style(false))
                .on_press(Message::RefreshDuplicates),
        ]
        .align_y(Alignment::Center);

        let mut list = column![].spacing(10);
        for g in report.groups.iter().take(60) {
            let mut inner = column![
                row![
                    text(format!("{} — {}", g.artist, g.title))
                        .size(14)
                        .color(theme::TEXT_PRIMARY)
                        .width(Length::Fill),
                    text(format!("{:.1} MiB recuperables", g.reclaimable_bytes as f64 / 1_048_576.0))
                        .size(12)
                        .color(theme::ACCENT_GOLD),
                ]
            ]
            .spacing(6);

            for t in &g.tracks {
                let keep = t.path == g.recommended_keep_path;
                let badge_color = if keep {
                    theme::ACCENT_TEAL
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
                        .style(theme::pill_style(badge_color)),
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
            list = list.push(container(inner).padding(14).width(Length::Fill).style(theme::card_style));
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
            .style(theme::card_style)
        };

        let kpis = row![
            stat_card("Pistas", self.stats.total_tracks.to_string(), theme::TEXT_PRIMARY),
            stat_card("Álbumes", self.stats.total_albums.to_string(), theme::ACCENT_GOLD),
            stat_card("Tamaño", format!("{gb:.2} GiB"), theme::TEXT_PRIMARY),
            stat_card("Moodbars", self.stats.with_moodbar.to_string(), theme::ACCENT_TEAL),
            stat_card(
                "ReplayGain",
                format!("{}/{}", self.stats.with_replaygain, self.stats.total_tracks),
                theme::ACCENT_GOLD_LIGHT,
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
                        .padding([10, 12])
                        .size(14)
                        .width(Length::Fill)
                        .style(theme::search_input_style),
                    button(
                        text(if self.scanning { "Escaneando…" } else { "Escanear ahora" }).size(14)
                    )
                    .padding([10, 18])
                    .style(theme::primary_button_style)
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
        .style(theme::card_style);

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
                        text("Guarda automáticamente en SQLite cada 25 pistas: puedes cancelar cuando quieras sin perder el progreso.")
                            .size(12)
                            .color(theme::TEXT_SECONDARY),
                    ]
                    .spacing(3)
                    .width(Length::Fill),
                    if self.rg_running {
                        button(text("Pausar / Guardar").size(13))
                            .padding([9, 16])
                            .style(theme::active_toggle_button_style(true))
                            .on_press(Message::CancelReplayGain)
                    } else {
                        button(text("Analizar pendientes").size(13))
                            .padding([9, 16])
                            .style(theme::primary_button_style)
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
        .style(theme::card_style);

        column![
            text("Biblioteca y ajustes").size(22).color(theme::TEXT_PRIMARY),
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

    fn view_player_bar(&self) -> Element<'_, Message> {
        let cur = self.queue.current();
        let left: Element<'_, Message> = if let Some(t) = cur {
            let key = format!("alb:{}::{}", t.artist, t.album);
            let rg_chip = match (self.rg_enabled, self.snap.applied_rg_db) {
                (true, Some(g)) => format!("RG {g:+.1}dB"),
                (true, None) => "RG s/m".into(),
                (false, _) => "RG off".into(),
            };
            row![
                self.cover_element(&key, &t.album, 58.0),
                column![
                    text(truncate(&t.title, 26))
                        .size(14)
                        .color(theme::TEXT_PRIMARY),
                    text(truncate(&t.artist, 26))
                        .size(12)
                        .color(theme::TEXT_SECONDARY),
                    text(format!("{} · {rg_chip}", t.format.to_uppercase()))
                        .size(10)
                        .color(theme::ACCENT_GOLD),
                ]
                .spacing(2),
            ]
            .spacing(12)
            .align_y(Alignment::Center)
            .width(Length::FillPortion(3))
            .into()
        } else {
            row![
                canvas(PlaceholderCover::from_label("A"))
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
        let repeat_label = match self.queue.repeat_mode() {
            RepeatMode::Off => "↻",
            RepeatMode::All => "↻ All",
            RepeatMode::One => "↻ 1",
        };
        let controls = row![
            button(text("⤮").size(14))
                .padding([6, 10])
                .style(theme::active_toggle_button_style(self.queue.is_shuffle()))
                .on_press(Message::ToggleShuffle),
            button(text("⏮").size(15))
                .padding([6, 10])
                .style(theme::ghost_button_style)
                .on_press(Message::PrevTrack),
            button(text(if is_playing { "⏸" } else { "▶" }).size(16))
                .padding([8, 18])
                .style(theme::primary_button_style)
                .on_press(Message::TogglePlayPause),
            button(text("⏭").size(15))
                .padding([6, 10])
                .style(theme::ghost_button_style)
                .on_press(Message::NextTrack),
            button(text(repeat_label).size(12))
                .padding([6, 10])
                .style(theme::active_toggle_button_style(
                    self.queue.repeat_mode() != RepeatMode::Off
                ))
                .on_press(Message::CycleRepeat),
        ]
        .spacing(8)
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
            on_seek: Box::new(Message::SeekRatio),
        })
        .width(Length::Fill)
        .height(26);

        let seek_row = row![
            text(format_ms(self.snap.position_ms))
                .size(11)
                .color(theme::TEXT_SECONDARY)
                .width(38),
            mood_bar,
            text(format_ms(dur_ms))
                .size(11)
                .color(theme::TEXT_SECONDARY)
                .width(38),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .width(Length::Fill);

        let center = column![controls, seek_row]
            .spacing(6)
            .align_x(Alignment::Center)
            .width(Length::FillPortion(6));

        let right = row![
            button(text("EQ").size(11))
                .padding([6, 8])
                .style(theme::active_toggle_button_style(self.page == Page::Eq))
                .on_press(Message::Navigate(Page::Eq)),
            button(text(if self.muted { "🔇" } else { "🔊" }).size(14))
                .padding([6, 8])
                .style(theme::ghost_button_style)
                .on_press(Message::ToggleMute),
            slider(0.0..=1.2, self.volume, Message::VolumeChanged)
                .step(0.02_f32)
                .width(105)
                .style(theme::gold_slider_style),
            text(format!("{:>3}%", (self.volume * 100.0).round() as i32))
                .size(11)
                .color(theme::TEXT_SECONDARY)
                .width(36),
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .width(Length::FillPortion(3));

        container(
            row![left, center, right]
                .spacing(16)
                .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .height(96)
        .padding([12, 20])
        .style(theme::player_bar_style)
        .into()
    }
}

fn main() -> iced::Result {
    iced::application(AinsucaApp::boot, AinsucaApp::update, AinsucaApp::view)
        .title(|state: &AinsucaApp| {
            if let Some(t) = state.queue.current() {
                format!("Ainsuca — {} — {}", t.artist, t.title)
            } else {
                "Ainsuca — Reproductor de música".to_string()
            }
        })
        .theme(|_state: &AinsucaApp| theme::app_theme())
        .subscription(AinsucaApp::subscription)
        .window(window::Settings {
            size: Size::new(1240.0, 800.0),
            min_size: Some(Size::new(920.0, 620.0)),
            ..Default::default()
        })
        .run()
}
