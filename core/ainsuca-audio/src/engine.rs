use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, mpsc};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::decoder::TrackDecoder;
use crate::dsp::{EQ_BAND_COUNT, GraphicEq, compute_replaygain_multiplier};
use crate::error::{AudioError, Result};
use crate::sink::{AudioSink, PipeWireCatSink};
use crate::stream::{FfmpegStreamReader, StreamPoll};
use crate::visualizer::{SpectrumAnalyzer, VisualizerFrame};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackState {
    Stopped,
    Playing,
    Paused,
}

#[derive(Debug, Clone)]
pub struct PlayItem {
    pub path: PathBuf,
    pub rg_gain_db: Option<f64>,
    pub rg_peak: Option<f64>,
    pub is_live: bool,
    pub referer: Option<String>,
    pub user_agent: Option<String>,
    pub duration_hint_ms: Option<u64>,
}

impl PlayItem {
    pub fn from_path(path: PathBuf) -> Self {
        Self {
            path,
            rg_gain_db: None,
            rg_peak: None,
            is_live: false,
            referer: None,
            user_agent: None,
            duration_hint_ms: None,
        }
    }

    pub fn from_stream(
        url: String,
        referer: Option<String>,
        user_agent: Option<String>,
        is_live: bool,
        duration_hint_ms: Option<u64>,
    ) -> Self {
        Self {
            path: PathBuf::from(url),
            rg_gain_db: None,
            rg_peak: None,
            is_live,
            referer,
            user_agent,
            duration_hint_ms,
        }
    }

    pub fn is_remote(&self) -> bool {
        let s = self.path.to_string_lossy();
        s.starts_with("http://") || s.starts_with("https://")
    }
}

impl From<PathBuf> for PlayItem {
    fn from(path: PathBuf) -> Self {
        Self::from_path(path)
    }
}

#[derive(Debug, Clone)]
pub struct PlaybackSnapshot {
    pub state: PlaybackState,
    pub current_path: Option<PathBuf>,
    pub position_ms: u64,
    pub duration_ms: Option<u64>,
    pub sample_rate: u32,
    pub channels: u16,
    pub volume: f32,
    pub is_live: bool,
    pub is_remote: bool,
    pub buffering: bool,
    pub buffer_ms: u64,
    pub replaygain_enabled: bool,
    pub preamp_db: f32,
    pub applied_rg_db: Option<f64>,
    /// Se incrementa en cada transición automática hacia `upcoming` (útil para sincronizar la cola).
    pub auto_transitions: u64,
    /// Se incrementa cuando la reproducción termina al final de la pista sin pista siguiente.
    pub eos_events: u64,
    pub visualizer: VisualizerFrame,
    pub last_error: Option<String>,
}

impl Default for PlaybackSnapshot {
    fn default() -> Self {
        Self {
            state: PlaybackState::Stopped,
            current_path: None,
            position_ms: 0,
            duration_ms: None,
            sample_rate: 0,
            channels: 0,
            volume: 1.0,
            is_live: false,
            is_remote: false,
            buffering: false,
            buffer_ms: 0,
            replaygain_enabled: true,
            preamp_db: 0.0,
            applied_rg_db: None,
            auto_transitions: 0,
            eos_events: 0,
            visualizer: VisualizerFrame::default(),
            last_error: None,
        }
    }
}

pub enum EngineCommand {
    /// Inicia reproducción de una secuencia simple de rutas (CLI).
    Play(Vec<PathBuf>),
    /// Inicia inmediatamente `item` (archivo local o stream HTTP/HTTPS) con ReplayGain opcional.
    PlayNow(PlayItem),
    /// Define la pista siguiente para pre-apertura gapless (controlada por `ainsuca-queue`).
    SetUpcoming(Option<PlayItem>),
    Pause,
    Resume,
    Stop,
    SeekMs(u64),
    SetVolume(f32),
    SetReplayGainEnabled(bool),
    SetPreampDb(f32),
    SetEqGains([f32; EQ_BAND_COUNT]),
    Next,
    Shutdown,
}

pub struct EngineHandle {
    tx: mpsc::Sender<EngineCommand>,
    snapshot: Arc<Mutex<PlaybackSnapshot>>,
    worker: Option<JoinHandle<()>>,
}

impl EngineHandle {
    pub fn spawn_pipewire() -> Self {
        Self::spawn_with_factory(|sr, ch| {
            PipeWireCatSink::open(sr, ch).map(|s| Box::new(s) as Box<dyn AudioSink>)
        })
    }

    pub fn spawn_with_factory<F>(sink_factory: F) -> Self
    where
        F: Fn(u32, u16) -> Result<Box<dyn AudioSink>> + Send + 'static,
    {
        let (tx, rx) = mpsc::channel::<EngineCommand>();
        let snapshot = Arc::new(Mutex::new(PlaybackSnapshot::default()));
        let snap_clone = Arc::clone(&snapshot);

        let worker = thread::Builder::new()
            .name("ainsuca-audio".into())
            .spawn(move || run_engine(rx, snap_clone, sink_factory))
            .ok();

        Self {
            tx,
            snapshot,
            worker,
        }
    }

    pub fn send(&self, cmd: EngineCommand) -> Result<()> {
        self.tx.send(cmd).map_err(|_| AudioError::EngineClosed)
    }

    pub fn snapshot(&self) -> PlaybackSnapshot {
        self.snapshot
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn join(mut self) {
        let _ = self.tx.send(EngineCommand::Shutdown);
        if let Some(h) = self.worker.take() {
            let _ = h.join();
        }
    }
}

impl Drop for EngineHandle {
    fn drop(&mut self) {
        let _ = self.tx.send(EngineCommand::Shutdown);
        if let Some(h) = self.worker.take() {
            let _ = h.join();
        }
    }
}

enum MediaReader {
    Local(TrackDecoder),
    Stream(FfmpegStreamReader),
}

impl MediaReader {
    fn open(item: &PlayItem, start_ms: u64) -> Result<Self> {
        if item.is_remote() {
            let url = item.path.to_string_lossy();
            let reader = FfmpegStreamReader::open(
                &url,
                item.referer.as_deref(),
                item.user_agent.as_deref(),
                item.is_live,
                item.duration_hint_ms,
                start_ms,
            )?;
            Ok(MediaReader::Stream(reader))
        } else {
            let mut d = TrackDecoder::open(&item.path)?;
            if start_ms > 0 {
                let _ = d.seek_to_ms(start_ms);
            }
            Ok(MediaReader::Local(d))
        }
    }

    fn sample_rate(&self) -> u32 {
        match self {
            MediaReader::Local(d) => d.info().sample_rate,
            MediaReader::Stream(s) => s.sample_rate(),
        }
    }

    fn channels(&self) -> u16 {
        match self {
            MediaReader::Local(d) => d.info().channels,
            MediaReader::Stream(s) => s.channels(),
        }
    }

    fn position_ms(&self) -> u64 {
        match self {
            MediaReader::Local(d) => d.position_ms(),
            MediaReader::Stream(s) => s.position_ms(),
        }
    }

    fn duration_ms(&self) -> Option<u64> {
        match self {
            MediaReader::Local(d) => d.info().duration_ms,
            MediaReader::Stream(s) => s.duration_ms(),
        }
    }

    fn is_buffering(&self) -> bool {
        match self {
            MediaReader::Local(_) => false,
            MediaReader::Stream(s) => s.is_buffering(),
        }
    }

    fn buffered_ms(&self) -> u64 {
        match self {
            MediaReader::Local(_) => 0,
            MediaReader::Stream(s) => s.buffered_ms(),
        }
    }

    fn poll_chunk(&mut self) -> Result<StreamPoll> {
        match self {
            MediaReader::Local(d) => match d.next_chunk()? {
                Some(c) => Ok(StreamPoll::Chunk(c)),
                None => Ok(StreamPoll::Eof),
            },
            MediaReader::Stream(s) => s.poll_chunk(Duration::from_millis(35)),
        }
    }
}

struct ActiveDeck {
    item: PlayItem,
    reader: MediaReader,
}

fn effective_gain(
    item: &PlayItem,
    volume: f32,
    replaygain_enabled: bool,
    preamp_db: f32,
) -> f32 {
    if replaygain_enabled
        && !item.is_remote()
        && let Some(rg_db) = item.rg_gain_db
    {
        let rg_mult = compute_replaygain_multiplier(rg_db, item.rg_peak, preamp_db as f64, true);
        volume * rg_mult
    } else {
        volume
    }
}

fn run_engine<F>(
    rx: mpsc::Receiver<EngineCommand>,
    snapshot: Arc<Mutex<PlaybackSnapshot>>,
    sink_factory: F,
) where
    F: Fn(u32, u16) -> Result<Box<dyn AudioSink>>,
{
    let mut playlist: VecDeque<PlayItem> = VecDeque::new();
    let mut upcoming_hint: Option<PlayItem> = None;
    let mut active_deck: Option<ActiveDeck> = None;
    let mut standby_deck: Option<ActiveDeck> = None;
    let mut sink: Option<Box<dyn AudioSink>> = None;
    let mut eq = GraphicEq::new(48_000, 2);
    let mut analyzer = SpectrumAnalyzer::new();
    let mut volume: f32 = 1.0;
    let mut replaygain_enabled: bool = true;
    let mut preamp_db: f32 = 0.0;
    let mut state = PlaybackState::Stopped;
    let mut auto_transitions: u64 = 0;
    let mut eos_events: u64 = 0;
    let mut last_error: Option<String> = None;

    let update_snap = |snap: &Arc<Mutex<PlaybackSnapshot>>,
                       state: PlaybackState,
                       deck: &Option<ActiveDeck>,
                       vol: f32,
                       rg_on: bool,
                       preamp: f32,
                       transitions: u64,
                       eos: u64,
                       err: &Option<String>| {
        let mut guard = snap.lock().unwrap_or_else(|e| e.into_inner());
        guard.state = state;
        guard.volume = vol;
        guard.replaygain_enabled = rg_on;
        guard.preamp_db = preamp;
        guard.auto_transitions = transitions;
        guard.eos_events = eos;
        guard.last_error = err.clone();
        if let Some(d) = deck {
            guard.current_path = Some(d.item.path.clone());
            guard.position_ms = d.reader.position_ms();
            guard.duration_ms = d.reader.duration_ms().or(d.item.duration_hint_ms);
            guard.sample_rate = d.reader.sample_rate();
            guard.channels = d.reader.channels();
            guard.is_live = d.item.is_live;
            guard.is_remote = d.item.is_remote();
            guard.buffering = d.reader.is_buffering();
            guard.buffer_ms = d.reader.buffered_ms();
            guard.applied_rg_db = if rg_on && !d.item.is_remote() {
                d.item.rg_gain_db
            } else {
                None
            };
        } else {
            guard.current_path = None;
            guard.position_ms = 0;
            guard.duration_ms = None;
            guard.is_live = false;
            guard.is_remote = false;
            guard.buffering = false;
            guard.buffer_ms = 0;
            guard.applied_rg_db = None;
        }
    };

    let ensure_sink = |sink: &mut Option<Box<dyn AudioSink>>,
                       eq: &mut GraphicEq,
                       sr: u32,
                       ch: u16|
     -> Result<()> {
        let needs_reopen = match sink {
            Some(s) => s.sample_rate() != sr || s.channels() != ch,
            None => true,
        };
        if needs_reopen {
            if let Some(mut old) = sink.take() {
                let _ = old.flush();
            }
            *sink = Some(sink_factory(sr, ch)?);
            eq.reconfigure(sr, ch);
        }
        Ok(())
    };

    let open_deck = |item: PlayItem, start_ms: u64| -> Result<ActiveDeck> {
        let reader = MediaReader::open(&item, start_ms)?;
        Ok(ActiveDeck { item, reader })
    };

    loop {
        loop {
            let cmd = if state == PlaybackState::Playing {
                match rx.try_recv() {
                    Ok(c) => c,
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => return,
                }
            } else {
                match rx.recv() {
                    Ok(c) => c,
                    Err(_) => return,
                }
            };

            match cmd {
                EngineCommand::Play(paths) => {
                    playlist = paths.into_iter().map(PlayItem::from_path).collect();
                    upcoming_hint = None;
                    standby_deck = None;
                    active_deck = None;
                    last_error = None;
                    while let Some(next_item) = playlist.pop_front() {
                        match open_deck(next_item, 0) {
                            Ok(deck) => {
                                if ensure_sink(
                                    &mut sink,
                                    &mut eq,
                                    deck.reader.sample_rate(),
                                    deck.reader.channels(),
                                )
                                .is_ok()
                                {
                                    active_deck = Some(deck);
                                    state = PlaybackState::Playing;
                                    break;
                                } else {
                                    last_error = Some("no se pudo abrir la salida de audio".into());
                                }
                            }
                            Err(e) => last_error = Some(e.to_string()),
                        }
                    }
                    update_snap(
                        &snapshot,
                        state,
                        &active_deck,
                        volume,
                        replaygain_enabled,
                        preamp_db,
                        auto_transitions,
                        eos_events,
                        &last_error,
                    );
                }
                EngineCommand::PlayNow(item) => {
                    playlist.clear();
                    upcoming_hint = None;
                    standby_deck = None;
                    active_deck = None;
                    last_error = None;
                    match open_deck(item, 0) {
                        Ok(deck) => {
                            match ensure_sink(
                                &mut sink,
                                &mut eq,
                                deck.reader.sample_rate(),
                                deck.reader.channels(),
                            ) {
                                Ok(()) => {
                                    active_deck = Some(deck);
                                    state = PlaybackState::Playing;
                                }
                                Err(e) => {
                                    last_error = Some(e.to_string());
                                    state = PlaybackState::Stopped;
                                }
                            }
                        }
                        Err(e) => {
                            last_error = Some(e.to_string());
                            state = PlaybackState::Stopped;
                        }
                    }
                    update_snap(
                        &snapshot,
                        state,
                        &active_deck,
                        volume,
                        replaygain_enabled,
                        preamp_db,
                        auto_transitions,
                        eos_events,
                        &last_error,
                    );
                }
                EngineCommand::SetUpcoming(next) => {
                    let matches_standby = match (&standby_deck, &next) {
                        (Some(s), Some(n)) => s.item.path == n.path,
                        _ => false,
                    };
                    if !matches_standby {
                        standby_deck = None;
                    }
                    upcoming_hint = next;
                }
                EngineCommand::Pause => {
                    if state == PlaybackState::Playing {
                        state = PlaybackState::Paused;
                        update_snap(
                            &snapshot,
                            state,
                            &active_deck,
                            volume,
                            replaygain_enabled,
                            preamp_db,
                            auto_transitions,
                            eos_events,
                            &last_error,
                        );
                    }
                }
                EngineCommand::Resume => {
                    if state == PlaybackState::Paused && active_deck.is_some() {
                        state = PlaybackState::Playing;
                        update_snap(
                            &snapshot,
                            state,
                            &active_deck,
                            volume,
                            replaygain_enabled,
                            preamp_db,
                            auto_transitions,
                            eos_events,
                            &last_error,
                        );
                    }
                }
                EngineCommand::Stop => {
                    state = PlaybackState::Stopped;
                    active_deck = None;
                    standby_deck = None;
                    upcoming_hint = None;
                    playlist.clear();
                    sink = None;
                    update_snap(
                        &snapshot,
                        state,
                        &active_deck,
                        volume,
                        replaygain_enabled,
                        preamp_db,
                        auto_transitions,
                        eos_events,
                        &last_error,
                    );
                }
                EngineCommand::SeekMs(ms) => {
                    if let Some(deck) = active_deck.as_mut() {
                        match &mut deck.reader {
                            MediaReader::Local(d) => {
                                if let Err(e) = d.seek_to_ms(ms) {
                                    last_error = Some(e.to_string());
                                }
                            }
                            MediaReader::Stream(_) if !deck.item.is_live => {
                                let item = deck.item.clone();
                                match open_deck(item, ms) {
                                    Ok(new_deck) => {
                                        active_deck = Some(new_deck);
                                        last_error = None;
                                    }
                                    Err(e) => last_error = Some(e.to_string()),
                                }
                            }
                            MediaReader::Stream(_) => {}
                        }
                        update_snap(
                            &snapshot,
                            state,
                            &active_deck,
                            volume,
                            replaygain_enabled,
                            preamp_db,
                            auto_transitions,
                            eos_events,
                            &last_error,
                        );
                    }
                }
                EngineCommand::SetVolume(v) => {
                    volume = if v.is_finite() {
                        v.clamp(0.0, 2.0)
                    } else {
                        volume
                    };
                    update_snap(
                        &snapshot,
                        state,
                        &active_deck,
                        volume,
                        replaygain_enabled,
                        preamp_db,
                        auto_transitions,
                        eos_events,
                        &last_error,
                    );
                }
                EngineCommand::SetReplayGainEnabled(enabled) => {
                    replaygain_enabled = enabled;
                    update_snap(
                        &snapshot,
                        state,
                        &active_deck,
                        volume,
                        replaygain_enabled,
                        preamp_db,
                        auto_transitions,
                        eos_events,
                        &last_error,
                    );
                }
                EngineCommand::SetPreampDb(db) => {
                    preamp_db = db.clamp(-12.0, 12.0);
                    update_snap(
                        &snapshot,
                        state,
                        &active_deck,
                        volume,
                        replaygain_enabled,
                        preamp_db,
                        auto_transitions,
                        eos_events,
                        &last_error,
                    );
                }
                EngineCommand::SetEqGains(gains) => {
                    eq.set_gains(gains);
                }
                EngineCommand::Next => {
                    active_deck = standby_deck.take().or_else(|| {
                        let next = upcoming_hint.take().or_else(|| playlist.pop_front())?;
                        match open_deck(next, 0) {
                            Ok(d) => Some(d),
                            Err(e) => {
                                last_error = Some(e.to_string());
                                None
                            }
                        }
                    });
                    if let Some(deck) = &active_deck {
                        if ensure_sink(
                            &mut sink,
                            &mut eq,
                            deck.reader.sample_rate(),
                            deck.reader.channels(),
                        )
                        .is_err()
                        {
                            active_deck = None;
                            state = PlaybackState::Stopped;
                        } else {
                            state = PlaybackState::Playing;
                        }
                    } else {
                        state = PlaybackState::Stopped;
                        sink = None;
                    }
                    update_snap(
                        &snapshot,
                        state,
                        &active_deck,
                        volume,
                        replaygain_enabled,
                        preamp_db,
                        auto_transitions,
                        eos_events,
                        &last_error,
                    );
                }
                EngineCommand::Shutdown => {
                    if let Some(mut s) = sink.take() {
                        let _ = s.flush();
                    }
                    return;
                }
            }
        }

        if state != PlaybackState::Playing {
            thread::sleep(Duration::from_millis(10));
            continue;
        }

        let Some(deck) = active_deck.as_mut() else {
            state = PlaybackState::Stopped;
            sink = None;
            update_snap(
                &snapshot,
                state,
                &active_deck,
                volume,
                replaygain_enabled,
                preamp_db,
                auto_transitions,
                eos_events,
                &last_error,
            );
            continue;
        };

        // Pre-apertura Dual-Deck en los últimos 3 s solo para pistas locales.
        if !deck.item.is_remote()
            && standby_deck.is_none()
            && let Some(dur) = deck.reader.duration_ms()
            && dur.saturating_sub(deck.reader.position_ms()) <= 3_000
            && let Some(next_item) = upcoming_hint.clone()
            && !next_item.is_remote()
        {
            upcoming_hint = None;
            standby_deck = open_deck(next_item, 0).ok();
        } else if !deck.item.is_remote()
            && standby_deck.is_none()
            && let Some(dur) = deck.reader.duration_ms()
            && dur.saturating_sub(deck.reader.position_ms()) <= 3_000
            && let Some(next_item) = playlist.pop_front()
            && !next_item.is_remote()
        {
            standby_deck = open_deck(next_item, 0).ok();
        }

        match deck.reader.poll_chunk() {
            Ok(StreamPoll::Buffering) => {
                let mut guard = snapshot.lock().unwrap_or_else(|e| e.into_inner());
                guard.state = state;
                guard.buffering = true;
                guard.buffer_ms = deck.reader.buffered_ms();
                guard.current_path = Some(deck.item.path.clone());
                guard.position_ms = deck.reader.position_ms();
                guard.duration_ms = deck.reader.duration_ms().or(deck.item.duration_hint_ms);
                guard.is_live = deck.item.is_live;
                guard.is_remote = deck.item.is_remote();
                continue;
            }
            Ok(StreamPoll::Chunk(mut chunk)) => {
                let gain = effective_gain(&deck.item, volume, replaygain_enabled, preamp_db);
                eq.process_interleaved(&mut chunk.samples, gain);
                let viz = analyzer.analyze_interleaved(
                    &chunk.samples,
                    chunk.channels,
                    chunk.sample_rate,
                );
                if let Some(s) = sink.as_mut()
                    && let Err(e) = s.write_f32(&chunk.samples)
                {
                    state = PlaybackState::Stopped;
                    active_deck = None;
                    sink = None;
                    last_error = Some(e.to_string());
                }
                {
                    let mut guard = snapshot.lock().unwrap_or_else(|e| e.into_inner());
                    guard.visualizer = viz;
                    guard.state = state;
                    guard.volume = volume;
                    guard.replaygain_enabled = replaygain_enabled;
                    guard.preamp_db = preamp_db;
                    guard.auto_transitions = auto_transitions;
                    guard.eos_events = eos_events;
                    guard.last_error = last_error.clone();
                    if let Some(d) = &active_deck {
                        guard.current_path = Some(d.item.path.clone());
                        guard.position_ms = d.reader.position_ms();
                        guard.duration_ms = d.reader.duration_ms().or(d.item.duration_hint_ms);
                        guard.sample_rate = d.reader.sample_rate();
                        guard.channels = d.reader.channels();
                        guard.is_live = d.item.is_live;
                        guard.is_remote = d.item.is_remote();
                        guard.buffering = d.reader.is_buffering();
                        guard.buffer_ms = d.reader.buffered_ms();
                        guard.applied_rg_db = if replaygain_enabled && !d.item.is_remote() {
                            d.item.rg_gain_db
                        } else {
                            None
                        };
                    } else {
                        guard.current_path = None;
                        guard.position_ms = 0;
                        guard.duration_ms = None;
                        guard.is_live = false;
                        guard.is_remote = false;
                        guard.buffering = false;
                        guard.buffer_ms = 0;
                        guard.applied_rg_db = None;
                    }
                }
            }
            res @ (Ok(StreamPoll::Eof) | Err(_)) => {
                let was_remote = active_deck
                    .as_ref()
                    .is_some_and(|d| d.item.is_remote());
                if let Err(e) = res {
                    last_error = Some(e.to_string());
                }
                // No saltar automáticamente de Radio/Streaming a la vieja cola local al terminar o fallar.
                let next_deck = if was_remote {
                    standby_deck = None;
                    None
                } else {
                    standby_deck.take().or_else(|| {
                        let next = upcoming_hint.take().or_else(|| playlist.pop_front())?;
                        match open_deck(next, 0) {
                            Ok(d) => Some(d),
                            Err(e) => {
                                last_error = Some(e.to_string());
                                None
                            }
                        }
                    })
                };
                if let Some(nd) = next_deck {
                    if ensure_sink(
                        &mut sink,
                        &mut eq,
                        nd.reader.sample_rate(),
                        nd.reader.channels(),
                    )
                    .is_ok()
                    {
                        active_deck = Some(nd);
                        auto_transitions += 1;
                    } else {
                        active_deck = None;
                        state = PlaybackState::Stopped;
                        sink = None;
                        eos_events += 1;
                    }
                } else {
                    if let Some(mut s) = sink.take() {
                        let _ = s.flush();
                    }
                    active_deck = None;
                    state = PlaybackState::Stopped;
                    eos_events += 1;
                }
                update_snap(
                    &snapshot,
                    state,
                    &active_deck,
                    volume,
                    replaygain_enabled,
                    preamp_db,
                    auto_transitions,
                    eos_events,
                    &last_error,
                );
            }
        }
    }
}
