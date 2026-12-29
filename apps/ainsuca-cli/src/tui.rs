use std::io::{self, Stdout};
use std::path::PathBuf;
use std::time::Duration;

use ainsuca_audio::{
    EQ_BAND_COUNT, EngineCommand, EngineHandle, PlayItem, PlaybackSnapshot, PlaybackState,
};
use ainsuca_library::{LibraryDb, Moodbar, Track};
use ainsuca_queue::{PlayQueue, RepeatMode};
use anyhow::Result;
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use crossterm::execute;
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use ratatui::backend::CrosstermBackend;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, List, ListItem, ListState, Paragraph, Tabs};
use ratatui::{Frame, Terminal};

const EQ_LABELS: [&str; EQ_BAND_COUNT] = [
    "31", "62", "125", "250", "500", "1k", "2k", "4k", "8k", "16k",
];

pub struct EqPreset {
    pub name: &'static str,
    pub gains: [f32; EQ_BAND_COUNT],
}

pub const EQ_PRESETS: [EqPreset; 5] = [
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
enum View {
    Library,
    Queue,
    Eq,
}

impl View {
    fn index(self) -> usize {
        match self {
            View::Library => 0,
            View::Queue => 1,
            View::Eq => 2,
        }
    }

    fn next(self) -> Self {
        match self {
            View::Library => View::Queue,
            View::Queue => View::Eq,
            View::Eq => View::Library,
        }
    }
}

struct TerminalGuard;

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), LeaveAlternateScreen);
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

fn format_ms(ms: u64) -> String {
    let total_secs = ms / 1000;
    format!("{}:{:02}", total_secs / 60, total_secs % 60)
}

pub fn build_moodbar_spans(
    mood: Option<&Moodbar>,
    width: usize,
    progress: f32,
) -> Vec<Span<'static>> {
    if width == 0 {
        return Vec::new();
    }
    let ratio = progress.clamp(0.0, 1.0);
    let cursor = ((width as f32) * ratio).floor() as usize;
    let cursor = cursor.min(width.saturating_sub(1));

    match mood {
        Some(m) => {
            let cols = m.downsample(width);
            cols.into_iter()
                .enumerate()
                .map(|(i, [r, g, b])| {
                    if i == cursor {
                        Span::styled(
                            "┃",
                            Style::default()
                                .fg(Color::White)
                                .add_modifier(Modifier::BOLD),
                        )
                    } else if i < cursor {
                        Span::styled("█", Style::default().fg(Color::Rgb(r, g, b)))
                    } else {
                        let dr = ((r as u16) * 38 / 100) as u8;
                        let dg = ((g as u16) * 38 / 100) as u8;
                        let db = ((b as u16) * 38 / 100) as u8;
                        Span::styled("█", Style::default().fg(Color::Rgb(dr, dg, db)))
                    }
                })
                .collect()
        }
        None => (0..width)
            .map(|i| {
                if i == cursor {
                    Span::styled(
                        "┃",
                        Style::default()
                            .fg(Color::White)
                            .add_modifier(Modifier::BOLD),
                    )
                } else if i < cursor {
                    Span::styled("━", Style::default().fg(Color::Cyan))
                } else {
                    Span::styled("─", Style::default().fg(Color::DarkGray))
                }
            })
            .collect(),
    }
}

struct App {
    db: LibraryDb,
    engine: EngineHandle,
    queue: PlayQueue<Track>,
    all_tracks_count: usize,
    tracks: Vec<Track>,
    lib_state: ListState,
    queue_state: ListState,
    view: View,
    searching: bool,
    search_query: String,
    current_mood: Option<Moodbar>,
    eq_gains: [f32; EQ_BAND_COUNT],
    eq_selected_band: usize,
    eq_preset_name: &'static str,
    last_transitions: u64,
    last_eos: u64,
    last_error_seen: Option<String>,
    volume: f32,
    rg_enabled: bool,
    status_msg: String,
    should_quit: bool,
}

impl App {
    fn new(db: LibraryDb) -> Result<Self> {
        let tracks = db.list_tracks(None)?;
        let all_tracks_count = tracks.len();
        let mut lib_state = ListState::default();
        if !tracks.is_empty() {
            lib_state.select(Some(0));
        }

        let engine = EngineHandle::spawn_pipewire();
        let volume = 0.85_f32;
        let _ = engine.send(EngineCommand::SetVolume(volume));
        let _ = engine.send(EngineCommand::SetReplayGainEnabled(true));

        let status_msg = if all_tracks_count == 0 {
            "Biblioteca vacía: ejecuta primero `ainsuca scan <carpeta>`".into()
        } else {
            format!("{all_tracks_count} pistas listas · Enter para reproducir · / para buscar")
        };

        Ok(Self {
            db,
            engine,
            queue: PlayQueue::with_random_seed(),
            all_tracks_count,
            tracks,
            lib_state,
            queue_state: ListState::default(),
            view: View::Library,
            searching: false,
            search_query: String::new(),
            current_mood: None,
            eq_gains: [0.0; EQ_BAND_COUNT],
            eq_selected_band: 0,
            eq_preset_name: "Plano",
            last_transitions: 0,
            last_eos: 0,
            last_error_seen: None,
            volume,
            rg_enabled: true,
            status_msg,
            should_quit: false,
        })
    }

    fn reload_tracks(&mut self) {
        let result = if self.search_query.trim().is_empty() {
            self.db.list_tracks(None)
        } else {
            self.db.search(&self.search_query, 500)
        };
        match result {
            Ok(list) => {
                self.tracks = list;
                self.lib_state.select(if self.tracks.is_empty() {
                    None
                } else {
                    Some(0)
                });
            }
            Err(e) => {
                self.status_msg = format!("Error de búsqueda: {e}");
            }
        }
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
            .and_then(|p| Moodbar::from_path(std::path::Path::new(p)).ok());
    }

    fn play_current_from_queue(&mut self) {
        if let Some(track) = self.queue.current().cloned() {
            let item = track_to_play_item(&track);
            let _ = self.engine.send(EngineCommand::PlayNow(item));
            self.sync_upcoming();
            self.load_current_mood();
            let _ = self.db.increment_play_count(track.id);
            self.status_msg = format!("Reproduciendo: {} — {}", track.artist, track.title);
        }
    }

    fn play_selected_in_library(&mut self) {
        let Some(idx) = self.lib_state.selected() else {
            return;
        };
        if idx >= self.tracks.len() {
            return;
        }
        let shuffle = self.queue.is_shuffle();
        let repeat = self.queue.repeat_mode();
        self.queue.clear();
        self.queue.set_repeat_mode(repeat);
        self.queue.extend(self.tracks.iter().cloned());
        let _ = self.queue.jump_to(idx);
        if shuffle {
            self.queue.reshuffle();
        }
        self.queue_state.select(Some(if shuffle { 0 } else { idx }));
        self.play_current_from_queue();
    }

    fn play_selected_in_queue(&mut self) {
        if let Some(idx) = self.queue_state.selected()
            && self.queue.jump_to(idx).is_ok()
        {
            self.play_current_from_queue();
        }
    }

    fn apply_eq(&mut self) {
        let _ = self.engine.send(EngineCommand::SetEqGains(self.eq_gains));
    }

    fn poll_engine(&mut self, snap: &PlaybackSnapshot) {
        if snap.auto_transitions > self.last_transitions {
            let delta = snap.auto_transitions - self.last_transitions;
            self.last_transitions = snap.auto_transitions;
            for _ in 0..delta {
                if let Some(t) = self.queue.advance().cloned() {
                    let _ = self.db.increment_play_count(t.id);
                    self.status_msg = format!("Reproduciendo: {} — {}", t.artist, t.title);
                }
            }
            self.load_current_mood();
            self.sync_upcoming();
        }
        if snap.eos_events > self.last_eos {
            self.last_eos = snap.eos_events;
            self.status_msg = "Fin de la cola de reproducción".into();
        }
        if snap.last_error != self.last_error_seen {
            self.last_error_seen = snap.last_error.clone();
            if let Some(ref err) = snap.last_error {
                self.status_msg = format!("Audio: {err}");
            }
        }
    }

    fn move_selection(&mut self, delta: isize) {
        match self.view {
            View::Library => {
                move_list_state(&mut self.lib_state, self.tracks.len(), delta);
            }
            View::Queue => {
                move_list_state(&mut self.queue_state, self.queue.len(), delta);
            }
            View::Eq => {
                let step = if delta < 0 { 1.0 } else { -1.0 };
                let g = &mut self.eq_gains[self.eq_selected_band];
                *g = (*g + step).clamp(-12.0, 12.0);
                self.eq_preset_name = "Custom";
                self.apply_eq();
            }
        }
    }

    fn handle_key(&mut self, code: KeyCode, modifiers: KeyModifiers, snap: &PlaybackSnapshot) {
        if modifiers.contains(KeyModifiers::CONTROL) && matches!(code, KeyCode::Char('c') | KeyCode::Char('C')) {
            let _ = self.engine.send(EngineCommand::Stop);
            self.should_quit = true;
            return;
        }
        if self.searching {
            match code {
                KeyCode::Esc => {
                    self.searching = false;
                    if !self.search_query.is_empty() {
                        self.search_query.clear();
                        self.reload_tracks();
                    }
                }
                KeyCode::Enter => {
                    self.searching = false;
                }
                KeyCode::Backspace => {
                    self.search_query.pop();
                    self.reload_tracks();
                }
                KeyCode::Char(c) => {
                    self.search_query.push(c);
                    self.reload_tracks();
                }
                _ => {}
            }
            return;
        }

        match code {
            KeyCode::Char('q') => {
                let _ = self.engine.send(EngineCommand::Stop);
                self.should_quit = true;
            }
            KeyCode::Char('/') => {
                self.view = View::Library;
                self.searching = true;
            }
            KeyCode::Tab => {
                self.view = self.view.next();
            }
            KeyCode::Char('e') => {
                self.view = if self.view == View::Eq {
                    View::Library
                } else {
                    View::Eq
                };
            }
            KeyCode::Up | KeyCode::Char('k') => self.move_selection(-1),
            KeyCode::Down | KeyCode::Char('j') => self.move_selection(1),
            KeyCode::PageUp => {
                if self.view != View::Eq {
                    self.move_selection(-15);
                }
            }
            KeyCode::PageDown => {
                if self.view != View::Eq {
                    self.move_selection(15);
                }
            }
            KeyCode::Home => match self.view {
                View::Library if !self.tracks.is_empty() => self.lib_state.select(Some(0)),
                View::Queue if !self.queue.is_empty() => self.queue_state.select(Some(0)),
                _ => {}
            },
            KeyCode::End => match self.view {
                View::Library if !self.tracks.is_empty() => {
                    self.lib_state.select(Some(self.tracks.len() - 1));
                }
                View::Queue if !self.queue.is_empty() => {
                    self.queue_state.select(Some(self.queue.len() - 1));
                }
                _ => {}
            },
            KeyCode::Left => {
                if self.view == View::Eq {
                    self.eq_selected_band = self.eq_selected_band.saturating_sub(1);
                } else {
                    let target = snap.position_ms.saturating_sub(5_000);
                    let _ = self.engine.send(EngineCommand::SeekMs(target));
                }
            }
            KeyCode::Right => {
                if self.view == View::Eq {
                    self.eq_selected_band = (self.eq_selected_band + 1).min(EQ_BAND_COUNT - 1);
                } else {
                    let max_ms = snap.duration_ms.unwrap_or(u64::MAX);
                    let target = snap.position_ms.saturating_add(5_000).min(max_ms);
                    let _ = self.engine.send(EngineCommand::SeekMs(target));
                }
            }
            KeyCode::Enter => match self.view {
                View::Library => self.play_selected_in_library(),
                View::Queue => self.play_selected_in_queue(),
                View::Eq => {}
            },
            KeyCode::Char(' ') => match snap.state {
                PlaybackState::Playing => {
                    let _ = self.engine.send(EngineCommand::Pause);
                }
                PlaybackState::Paused => {
                    let _ = self.engine.send(EngineCommand::Resume);
                }
                PlaybackState::Stopped => {
                    if self.queue.current().is_some() {
                        self.play_current_from_queue();
                    } else if self.view == View::Library {
                        self.play_selected_in_library();
                    }
                }
            },
            KeyCode::Char('n') => {
                if self.queue.advance().is_some() {
                    self.play_current_from_queue();
                    if let Some(cur) = self.queue_state.selected() {
                        self.queue_state
                            .select(Some((cur + 1).min(self.queue.len().saturating_sub(1))));
                    }
                } else {
                    let _ = self.engine.send(EngineCommand::Stop);
                }
            }
            KeyCode::Char('p') => {
                if snap.position_ms > 3_000 {
                    let _ = self.engine.send(EngineCommand::SeekMs(0));
                } else if self.queue.previous().is_some() {
                    self.play_current_from_queue();
                    if let Some(cur) = self.queue_state.selected() {
                        self.queue_state.select(Some(cur.saturating_sub(1)));
                    }
                }
            }
            KeyCode::Char('+') | KeyCode::Char('=') => {
                self.volume = (self.volume + 0.05).min(1.5);
                let _ = self.engine.send(EngineCommand::SetVolume(self.volume));
            }
            KeyCode::Char('-') | KeyCode::Char('_') => {
                self.volume = (self.volume - 0.05).max(0.0);
                let _ = self.engine.send(EngineCommand::SetVolume(self.volume));
            }
            KeyCode::Char('s') => {
                let next = !self.queue.is_shuffle();
                self.queue.set_shuffle(next);
                self.sync_upcoming();
                self.status_msg = if next {
                    "Shuffle activado"
                } else {
                    "Shuffle desactivado"
                }
                .into();
            }
            KeyCode::Char('r') => {
                let next = match self.queue.repeat_mode() {
                    RepeatMode::Off => RepeatMode::All,
                    RepeatMode::All => RepeatMode::One,
                    RepeatMode::One => RepeatMode::Off,
                };
                self.queue.set_repeat_mode(next);
                self.sync_upcoming();
                let label = match next {
                    RepeatMode::Off => "Desactivado",
                    RepeatMode::All => "Todo",
                    RepeatMode::One => "Una canción",
                };
                self.status_msg = format!("Repetir: {label}");
            }
            KeyCode::Char('g') => {
                self.rg_enabled = !self.rg_enabled;
                let _ = self
                    .engine
                    .send(EngineCommand::SetReplayGainEnabled(self.rg_enabled));
                self.status_msg = if self.rg_enabled {
                    "ReplayGain 2.0 activado"
                } else {
                    "ReplayGain desactivado"
                }
                .into();
            }
            KeyCode::Char('a') => {
                if self.view == View::Library
                    && let Some(idx) = self.lib_state.selected()
                    && let Some(t) = self.tracks.get(idx).cloned()
                {
                    let label = format!("{} — {}", t.artist, t.title);
                    self.queue.push(t);
                    self.sync_upcoming();
                    self.status_msg = format!("Agregada a la cola: {label}");
                }
            }
            KeyCode::Char('A') => {
                if self.view == View::Library
                    && let Some(idx) = self.lib_state.selected()
                    && let Some(t) = self.tracks.get(idx).cloned()
                {
                    let label = format!("{} — {}", t.artist, t.title);
                    self.queue.play_next(t);
                    self.sync_upcoming();
                    self.status_msg = format!("Sonará a continuación: {label}");
                }
            }
            KeyCode::Char('d') => {
                if self.view == View::Queue
                    && let Some(idx) = self.queue_state.selected()
                    && let Ok(removed) = self.queue.remove_at_order_pos(idx)
                {
                    self.sync_upcoming();
                    if self.queue.is_empty() {
                        self.queue_state.select(None);
                    } else if idx >= self.queue.len() {
                        self.queue_state.select(Some(self.queue.len() - 1));
                    }
                    self.status_msg = format!("Quitada de cola: {}", removed.title);
                }
            }
            KeyCode::Char('u') => {
                if self.queue.undo() {
                    self.sync_upcoming();
                    self.load_current_mood();
                    if self.queue.is_empty() {
                        self.queue_state.select(None);
                    } else if let Some(s) = self.queue_state.selected() {
                        self.queue_state.select(Some(s.min(self.queue.len() - 1)));
                    }
                    self.status_msg = "Deshacer en cola".into();
                }
            }
            KeyCode::Char('U') => {
                if self.queue.redo() {
                    self.sync_upcoming();
                    self.load_current_mood();
                    if self.queue.is_empty() {
                        self.queue_state.select(None);
                    } else if let Some(s) = self.queue_state.selected() {
                        self.queue_state.select(Some(s.min(self.queue.len() - 1)));
                    }
                    self.status_msg = "Rehacer en cola".into();
                }
            }
            KeyCode::Char(d @ '1'..='5') if self.view == View::Eq => {
                let p_idx = (d as u8 - b'1') as usize;
                let preset = &EQ_PRESETS[p_idx];
                self.eq_gains = preset.gains;
                self.eq_preset_name = preset.name;
                self.apply_eq();
                self.status_msg = format!("EQ preset: {}", preset.name);
            }
            _ => {}
        }
    }

    fn render(&mut self, frame: &mut Frame, snap: &PlaybackSnapshot) {
        let root = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(3),
                Constraint::Min(6),
                Constraint::Length(6),
            ])
            .split(frame.area());

        self.render_header(frame, root[0]);
        match self.view {
            View::Library => self.render_library(frame, root[1]),
            View::Queue => self.render_queue(frame, root[1]),
            View::Eq => self.render_eq(frame, root[1]),
        }
        self.render_now_playing(frame, root[2], snap);
    }

    fn render_header(&self, frame: &mut Frame, area: Rect) {
        let chunks = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Length(28),
                Constraint::Length(30),
                Constraint::Min(20),
            ])
            .split(area);

        let title = Paragraph::new(Line::from(vec![
            Span::styled(
                " Ainsuca ",
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("({} pistas)", self.all_tracks_count),
                Style::default().fg(Color::DarkGray),
            ),
        ]))
        .block(Block::default().borders(Borders::ALL));
        frame.render_widget(title, chunks[0]);

        let tabs = Tabs::new(vec!["Biblioteca", "Cola", "EQ"])
            .select(self.view.index())
            .highlight_style(
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            )
            .block(Block::default().borders(Borders::ALL));
        frame.render_widget(tabs, chunks[1]);

        let search_border = if self.searching {
            Style::default().fg(Color::Yellow)
        } else {
            Style::default().fg(Color::DarkGray)
        };
        let search_text = if self.search_query.is_empty() && !self.searching {
            "/ Buscar (FTS5 sin tildes)...".to_string()
        } else if self.searching {
            format!("{}▏", self.search_query)
        } else {
            self.search_query.clone()
        };
        let search_box = Paragraph::new(search_text).block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(search_border)
                .title(format!(" {} res. ", self.tracks.len())),
        );
        frame.render_widget(search_box, chunks[2]);
    }

    fn render_library(&mut self, frame: &mut Frame, area: Rect) {
        let current_path = self.queue.current().map(|t| t.path.as_str());
        let items: Vec<ListItem> = self
            .tracks
            .iter()
            .map(|t| {
                let is_playing = current_path == Some(t.path.as_str());
                let prefix = if is_playing { "▶ " } else { "  " };
                let mood_tag = if t.mood_path.is_some() { "M" } else { "·" };
                let rg_tag = t
                    .rg_track_gain_db
                    .map(|g| format!("{g:+5.1}"))
                    .unwrap_or_else(|| "  -- ".into());
                let line = Line::from(vec![
                    Span::styled(
                        prefix,
                        Style::default().fg(if is_playing { Color::Green } else { Color::Reset }),
                    ),
                    Span::styled(
                        format!("{:>5} ", format_ms(t.duration_ms)),
                        Style::default().fg(Color::DarkGray),
                    ),
                    Span::styled(
                        format!("[{mood_tag}] "),
                        Style::default().fg(if t.mood_path.is_some() {
                            Color::Magenta
                        } else {
                            Color::DarkGray
                        }),
                    ),
                    Span::styled(
                        format!("{:<24} ", truncate(&t.artist, 24)),
                        Style::default().fg(Color::Cyan),
                    ),
                    Span::styled(
                        format!("{:<32} ", truncate(&t.title, 32)),
                        Style::default().add_modifier(if is_playing {
                            Modifier::BOLD
                        } else {
                            Modifier::empty()
                        }),
                    ),
                    Span::styled(
                        format!("{:<20} ", truncate(&t.album, 20)),
                        Style::default().fg(Color::Gray),
                    ),
                    Span::styled(
                        format!("{:<4} {rg_tag}dB", t.format),
                        Style::default().fg(Color::DarkGray),
                    ),
                ]);
                ListItem::new(line)
            })
            .collect();

        let list = List::new(items)
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .title(" Biblioteca Local "),
            )
            .highlight_style(
                Style::default()
                    .bg(Color::Rgb(32, 48, 64))
                    .add_modifier(Modifier::BOLD),
            )
            .highlight_symbol("▸ ");
        frame.render_stateful_widget(list, area, &mut self.lib_state);
    }

    fn render_queue(&mut self, frame: &mut Frame, area: Rect) {
        let current_path = self.queue.current().map(|t| t.path.as_str());
        let ordered = self.queue.ordered_items();
        let items: Vec<ListItem> = ordered
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let is_cur = current_path == Some(t.path.as_str());
                let mark = if is_cur { "▶ " } else { "  " };
                let line = Line::from(vec![
                    Span::styled(
                        format!("{mark}{:>3}. ", i + 1),
                        Style::default().fg(if is_cur { Color::Green } else { Color::DarkGray }),
                    ),
                    Span::styled(
                        format!("{} — {} ", t.artist, t.title),
                        Style::default().add_modifier(if is_cur {
                            Modifier::BOLD
                        } else {
                            Modifier::empty()
                        }),
                    ),
                    Span::styled(
                        format!("({}) [{}]", format_ms(t.duration_ms), t.format),
                        Style::default().fg(Color::DarkGray),
                    ),
                ]);
                ListItem::new(line)
            })
            .collect();

        let title = format!(
            " Cola ({} pistas · historial {} · u/U undo/redo · d quitar) ",
            self.queue.len(),
            self.queue.history().len()
        );
        let list = List::new(items)
            .block(Block::default().borders(Borders::ALL).title(title))
            .highlight_style(
                Style::default()
                    .bg(Color::Rgb(32, 48, 64))
                    .add_modifier(Modifier::BOLD),
            )
            .highlight_symbol("▸ ");
        frame.render_stateful_widget(list, area, &mut self.queue_state);
    }

    fn render_eq(&self, frame: &mut Frame, area: Rect) {
        let block = Block::default().borders(Borders::ALL).title(format!(
            " EQ 10 bandas — {} (←/→ banda · ↑/↓ ±1 dB · 1 Plano · 2 Rock · 3 Graves · 4 Vocal · 5 Electrónica) ",
            self.eq_preset_name
        ));
        let inner = block.inner(area);
        frame.render_widget(block, area);

        let rows: Vec<Line> = (0..EQ_BAND_COUNT)
            .map(|i| {
                let g = self.eq_gains[i];
                let selected = i == self.eq_selected_band;
                let normalized = ((g + 12.0) / 24.0 * 32.0).round() as usize;
                let filled = normalized.min(32);
                let mut bar = String::with_capacity(32);
                for pos in 0..32 {
                    if pos == 16 {
                        bar.push('│');
                    } else if (g >= 0.0 && pos > 16 && pos <= filled)
                        || (g < 0.0 && pos >= filled && pos < 16)
                    {
                        bar.push('█');
                    } else {
                        bar.push('·');
                    }
                }
                let style = if selected {
                    Style::default()
                        .fg(Color::Yellow)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default()
                };
                Line::from(vec![
                    Span::styled(format!("  {:>4} Hz  ", EQ_LABELS[i]), style),
                    Span::styled(bar, if selected { style } else { Style::default().fg(Color::Cyan) }),
                    Span::styled(format!("  {g:+5.1} dB"), style),
                ])
            })
            .collect();

        frame.render_widget(Paragraph::new(rows), inner);
    }

    fn render_now_playing(&self, frame: &mut Frame, area: Rect, snap: &PlaybackSnapshot) {
        let block = Block::default()
            .borders(Borders::ALL)
            .title(format!(" {} ", self.status_msg));
        let inner = block.inner(area);
        frame.render_widget(block, area);

        let state_icon = match snap.state {
            PlaybackState::Playing => "▶",
            PlaybackState::Paused => "⏸",
            PlaybackState::Stopped => "⏹",
        };
        let track_line = if let Some(t) = self.queue.current() {
            let rg_label = match (self.rg_enabled, snap.applied_rg_db) {
                (true, Some(g)) => format!(" · RG {g:+.1} dB"),
                (true, None) => " · RG sin medir".into(),
                (false, _) => " · RG off".into(),
            };
            Line::from(vec![
                Span::styled(
                    format!("{state_icon} {} — {} ", t.artist, t.title),
                    Style::default()
                        .fg(Color::White)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    format!(
                        "· {} · {} {} Hz{rg_label}",
                        t.album,
                        t.format.to_uppercase(),
                        if snap.sample_rate > 0 {
                            snap.sample_rate
                        } else {
                            t.sample_rate_hz.unwrap_or(0)
                        }
                    ),
                    Style::default().fg(Color::Gray),
                ),
            ])
        } else {
            Line::from(Span::styled(
                format!("{state_icon} Nada en reproducción"),
                Style::default().fg(Color::DarkGray),
            ))
        };

        let dur_ms = snap.duration_ms.unwrap_or(0);
        let progress = if dur_ms > 0 {
            snap.position_ms as f32 / dur_ms as f32
        } else {
            0.0
        };
        let mood_spans =
            build_moodbar_spans(self.current_mood.as_ref(), inner.width as usize, progress);

        let rpt_label = match self.queue.repeat_mode() {
            RepeatMode::Off => "Off",
            RepeatMode::All => "All",
            RepeatMode::One => "One",
        };
        let info_line = Line::from(vec![
            Span::styled(
                format!(
                    "{} / {}   Vol {:>3}%   ",
                    format_ms(snap.position_ms),
                    format_ms(dur_ms),
                    (self.volume * 100.0).round() as i32
                ),
                Style::default().fg(Color::Cyan),
            ),
            badge("[SHF]", self.queue.is_shuffle()),
            Span::raw(" "),
            badge(&format!("[RPT:{rpt_label}]"), self.queue.repeat_mode() != RepeatMode::Off),
            Span::raw(" "),
            badge("[RG]", self.rg_enabled),
            Span::raw(" "),
            Span::styled(
                format!("[EQ:{}]", self.eq_preset_name),
                Style::default().fg(Color::Yellow),
            ),
        ]);

        let help_line = Line::from(Span::styled(
            "Enter:Play  Space:Pausa  n/p:Sig/Ant  ←/→:±5s  +/-:Vol  s:Shuffle  r:Repeat  g:RG  a/A:Cola/Sig  Tab:Vista  e:EQ  /:Buscar  q:Salir",
            Style::default().fg(Color::DarkGray),
        ));

        frame.render_widget(
            Paragraph::new(vec![track_line, Line::from(mood_spans), info_line, help_line]),
            inner,
        );
    }
}

fn badge(label: &str, active: bool) -> Span<'static> {
    Span::styled(
        label.to_string(),
        Style::default().fg(if active {
            Color::Green
        } else {
            Color::DarkGray
        }),
    )
}

fn move_list_state(state: &mut ListState, len: usize, delta: isize) {
    if len == 0 {
        state.select(None);
        return;
    }
    let cur = state.selected().unwrap_or(0) as isize;
    let next = (cur + delta).clamp(0, len as isize - 1) as usize;
    state.select(Some(next));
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

pub fn run_tui(db: LibraryDb) -> Result<()> {
    enable_raw_mode()?;
    let mut stdout: Stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let _guard = TerminalGuard;

    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;
    let mut app = App::new(db)?;

    while !app.should_quit {
        let snap = app.engine.snapshot();
        app.poll_engine(&snap);
        terminal.draw(|f| app.render(f, &snap))?;

        if event::poll(Duration::from_millis(120))?
            && let Event::Key(key) = event::read()?
            && matches!(key.kind, KeyEventKind::Press | KeyEventKind::Repeat)
        {
            app.handle_key(key.code, key.modifiers, &snap);
        }
    }

    drop(app); // Garantiza que el motor de audio cierre antes de restaurar la terminal.
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ainsuca_library::MOODBAR_BYTES;

    #[test]
    fn moodbar_spans_render_cursor_and_dim_future() {
        let mut raw = vec![0u8; MOODBAR_BYTES];
        for i in 0..1000 {
            raw[i * 3] = 200;
            raw[i * 3 + 1] = 100;
            raw[i * 3 + 2] = 50;
        }
        let mood = Moodbar::from_bytes(&raw, std::path::Path::new("x.mood")).unwrap();
        let spans = build_moodbar_spans(Some(&mood), 10, 0.5);
        assert_eq!(spans.len(), 10);
        assert_eq!(spans[5].content.as_ref(), "┃");
        assert_eq!(spans[0].style.fg, Some(Color::Rgb(200, 100, 50)));
        assert_eq!(spans[9].style.fg, Some(Color::Rgb(76, 38, 19)));
    }
}
