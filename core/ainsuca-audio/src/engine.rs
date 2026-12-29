use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, mpsc};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::decoder::TrackDecoder;
use crate::dsp::{EQ_BAND_COUNT, GraphicEq};
use crate::error::{AudioError, Result};
use crate::sink::{AudioSink, PipeWireCatSink};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackState {
    Stopped,
    Playing,
    Paused,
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
        }
    }
}

pub enum EngineCommand {
    Play(Vec<PathBuf>),
    Pause,
    Resume,
    Stop,
    SeekMs(u64),
    SetVolume(f32),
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

fn run_engine<F>(
    rx: mpsc::Receiver<EngineCommand>,
    snapshot: Arc<Mutex<PlaybackSnapshot>>,
    sink_factory: F,
) where
    F: Fn(u32, u16) -> Result<Box<dyn AudioSink>>,
{
    let mut playlist: VecDeque<PathBuf> = VecDeque::new();
    let mut active_deck: Option<TrackDecoder> = None;
    let mut standby_deck: Option<TrackDecoder> = None;
    let mut sink: Option<Box<dyn AudioSink>> = None;
    let mut eq = GraphicEq::new(48_000, 2);
    let mut volume: f32 = 1.0;
    let mut state = PlaybackState::Stopped;

    let update_snap = |snap: &Arc<Mutex<PlaybackSnapshot>>,
                       state: PlaybackState,
                       deck: &Option<TrackDecoder>,
                       vol: f32| {
        let mut guard = snap.lock().unwrap();
        guard.state = state;
        guard.volume = vol;
        if let Some(d) = deck {
            guard.current_path = Some(d.info().path.clone());
            guard.position_ms = d.position_ms();
            guard.duration_ms = d.info().duration_ms;
            guard.sample_rate = d.info().sample_rate;
            guard.channels = d.info().channels;
        } else {
            guard.current_path = None;
            guard.position_ms = 0;
            guard.duration_ms = None;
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

    loop {
        // Procesar todos los comandos pendientes; esperar bloqueando si no estamos reproduciendo.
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
                    playlist = paths.into_iter().collect();
                    standby_deck = None;
                    active_deck = None;
                    while let Some(next_path) = playlist.pop_front() {
                        if let Ok(deck) = TrackDecoder::open(&next_path) {
                            let info = deck.info().clone();
                            if ensure_sink(&mut sink, &mut eq, info.sample_rate, info.channels).is_ok()
                            {
                                active_deck = Some(deck);
                                state = PlaybackState::Playing;
                                break;
                            }
                        }
                    }
                    update_snap(&snapshot, state, &active_deck, volume);
                }
                EngineCommand::Pause => {
                    if state == PlaybackState::Playing {
                        state = PlaybackState::Paused;
                        update_snap(&snapshot, state, &active_deck, volume);
                    }
                }
                EngineCommand::Resume => {
                    if state == PlaybackState::Paused && active_deck.is_some() {
                        state = PlaybackState::Playing;
                        update_snap(&snapshot, state, &active_deck, volume);
                    }
                }
                EngineCommand::Stop => {
                    state = PlaybackState::Stopped;
                    active_deck = None;
                    standby_deck = None;
                    playlist.clear();
                    sink = None;
                    update_snap(&snapshot, state, &active_deck, volume);
                }
                EngineCommand::SeekMs(ms) => {
                    if let Some(deck) = active_deck.as_mut() {
                        let _ = deck.seek_to_ms(ms);
                        update_snap(&snapshot, state, &active_deck, volume);
                    }
                }
                EngineCommand::SetVolume(v) => {
                    volume = v.clamp(0.0, 2.0);
                    update_snap(&snapshot, state, &active_deck, volume);
                }
                EngineCommand::SetEqGains(gains) => {
                    eq.set_gains(gains);
                }
                EngineCommand::Next => {
                    active_deck = standby_deck.take().or_else(|| {
                        playlist
                            .pop_front()
                            .and_then(|p| TrackDecoder::open(&p).ok())
                    });
                    if let Some(deck) = &active_deck {
                        let info = deck.info().clone();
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
                    update_snap(&snapshot, state, &active_deck, volume);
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
            update_snap(&snapshot, state, &active_deck, volume);
            continue;
        };

        // Dual-deck ligero: pre-abrir la siguiente pista en los últimos 3 segundos.
        if standby_deck.is_none()
            && !playlist.is_empty()
            && let Some(dur) = deck.info().duration_ms
            && dur.saturating_sub(deck.position_ms()) <= 3_000
            && let Some(next_path) = playlist.pop_front()
        {
            standby_deck = TrackDecoder::open(&next_path).ok();
        }

        match deck.next_chunk() {
            Ok(Some(mut chunk)) => {
                eq.process_interleaved(&mut chunk.samples, volume);
                if let Some(s) = sink.as_mut()
                    && s.write_f32(&chunk.samples).is_err()
                {
                    state = PlaybackState::Stopped;
                    active_deck = None;
                    sink = None;
                }
                update_snap(&snapshot, state, &active_deck, volume);
            }
            Ok(None) | Err(_) => {
                // Transición gapless directa si standby tiene el mismo sample rate y canales.
                let next_deck = standby_deck.take().or_else(|| {
                    playlist
                        .pop_front()
                        .and_then(|p| TrackDecoder::open(&p).ok())
                });
                if let Some(nd) = next_deck {
                    let info = nd.info().clone();
                    if ensure_sink(&mut sink, &mut eq, info.sample_rate, info.channels).is_ok() {
                        active_deck = Some(nd);
                    } else {
                        active_deck = None;
                        state = PlaybackState::Stopped;
                        sink = None;
                    }
                } else {
                    if let Some(mut s) = sink.take() {
                        let _ = s.flush();
                    }
                    active_deck = None;
                    state = PlaybackState::Stopped;
                }
                update_snap(&snapshot, state, &active_deck, volume);
            }
        }
    }
}
