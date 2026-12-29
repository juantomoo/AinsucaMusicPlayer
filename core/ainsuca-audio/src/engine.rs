use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, mpsc};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::decoder::TrackDecoder;
use crate::dsp::{EQ_BAND_COUNT, GraphicEq, compute_replaygain_multiplier};
use crate::error::{AudioError, Result};
use crate::sink::{AudioSink, PipeWireCatSink};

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
}

impl PlayItem {
    pub fn from_path(path: PathBuf) -> Self {
        Self {
            path,
            rg_gain_db: None,
            rg_peak: None,
        }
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
    pub replaygain_enabled: bool,
    pub preamp_db: f32,
    pub applied_rg_db: Option<f64>,
    /// Se incrementa en cada transición automática hacia `upcoming` (útil para sincronizar la cola TUI/UI).
    pub auto_transitions: u64,
    /// Se incrementa cuando la reproducción termina al final de la pista sin pista siguiente.
    pub eos_events: u64,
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
            replaygain_enabled: true,
            preamp_db: 0.0,
            applied_rg_db: None,
            auto_transitions: 0,
            eos_events: 0,
            last_error: None,
        }
    }
}

pub enum EngineCommand {
    /// Inicia reproducción de una secuencia simple de rutas (CLI).
    Play(Vec<PathBuf>),
    /// Inicia inmediatamente `item` con metadatos de ReplayGain opcionales.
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
            .expect("no se pudo crear el hilo de audio");

        Self {
            tx,
            snapshot,
            worker: Some(worker),
        }
    }

    pub fn send(&self, cmd: EngineCommand) -> Result<()> {
        self.tx.send(cmd).map_err(|_| AudioError::EngineClosed)
    }

    pub fn snapshot(&self) -> PlaybackSnapshot {
        self.snapshot.lock().unwrap().clone()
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

struct ActiveDeck {
    item: PlayItem,
    decoder: TrackDecoder,
}

fn effective_gain(
    item: &PlayItem,
    volume: f32,
    replaygain_enabled: bool,
    preamp_db: f32,
) -> f32 {
    if replaygain_enabled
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
        let mut guard = snap.lock().unwrap();
        guard.state = state;
        guard.volume = vol;
        guard.replaygain_enabled = rg_on;
        guard.preamp_db = preamp;
        guard.auto_transitions = transitions;
        guard.eos_events = eos;
        guard.last_error = err.clone();
        if let Some(d) = deck {
            guard.current_path = Some(d.decoder.info().path.clone());
            guard.position_ms = d.decoder.position_ms();
            guard.duration_ms = d.decoder.info().duration_ms;
            guard.sample_rate = d.decoder.info().sample_rate;
            guard.channels = d.decoder.info().channels;
            guard.applied_rg_db = if rg_on { d.item.rg_gain_db } else { None };
        } else {
            guard.current_path = None;
            guard.position_ms = 0;
            guard.duration_ms = None;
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

    let open_deck = |item: PlayItem| -> Result<ActiveDeck> {
        let decoder = TrackDecoder::open(&item.path)?;
        Ok(ActiveDeck { item, decoder })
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
                        match open_deck(next_item) {
                            Ok(deck) => {
                                let info = deck.decoder.info().clone();
                                if ensure_sink(&mut sink, &mut eq, info.sample_rate, info.channels)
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
                    match open_deck(item) {
                        Ok(deck) => {
                            let info = deck.decoder.info().clone();
                            match ensure_sink(&mut sink, &mut eq, info.sample_rate, info.channels) {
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
                    // Si cambia la sugerencia externa (ej. usuario activó Shuffle), invalidar standby viejo.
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
                        let _ = deck.decoder.seek_to_ms(ms);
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
                    volume = v.clamp(0.0, 2.0);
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
                        open_deck(next).ok()
                    });
                    if let Some(deck) = &active_deck {
                        let info = deck.decoder.info().clone();
                        if ensure_sink(&mut sink, &mut eq, info.sample_rate, info.channels).is_err()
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

        // Pre-apertura Dual-Deck en los últimos 3 s usando `upcoming_hint` o `playlist`.
        if standby_deck.is_none()
            && let Some(dur) = deck.decoder.info().duration_ms
            && dur.saturating_sub(deck.decoder.position_ms()) <= 3_000
            && let Some(next_item) = upcoming_hint.take().or_else(|| playlist.pop_front())
        {
            standby_deck = open_deck(next_item).ok();
        }

        match deck.decoder.next_chunk() {
            Ok(Some(mut chunk)) => {
                let gain = effective_gain(&deck.item, volume, replaygain_enabled, preamp_db);
                eq.process_interleaved(&mut chunk.samples, gain);
                if let Some(s) = sink.as_mut()
                    && s.write_f32(&chunk.samples).is_err()
                {
                    state = PlaybackState::Stopped;
                    active_deck = None;
                    sink = None;
                    last_error = Some("error escribiendo en la salida de audio".into());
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
            Ok(None) | Err(_) => {
                let next_deck = standby_deck.take().or_else(|| {
                    let next = upcoming_hint.take().or_else(|| playlist.pop_front())?;
                    open_deck(next).ok()
                });
                if let Some(nd) = next_deck {
                    let info = nd.decoder.info().clone();
                    if ensure_sink(&mut sink, &mut eq, info.sample_rate, info.channels).is_ok() {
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
