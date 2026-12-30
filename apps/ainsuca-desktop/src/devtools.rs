use std::collections::VecDeque;
use std::path::Path;
use std::sync::mpsc;
use std::time::{SystemTime, UNIX_EPOCH};

use ainsuca_audio::PlaybackState;
use ainsuca_online::{RadioCategory, StreamingSource};
use iced::window::Screenshot;
use iced::{Size, Task, window};
use serde_json::{Value, json};

use crate::settings::{AccentPreset, CardStyle, CornerRadius, ThemePreset};
use crate::ui_types::QueueTab;
use crate::{AinsucaApp, Message, Page, StageMode};

#[derive(Debug, Clone)]
pub struct DevEvent {
    pub ts_ms: u64,
    pub level: &'static str,
    pub message: String,
}

#[derive(Default)]
pub struct DevToolsState {
    pub events: VecDeque<DevEvent>,
    pub pending_screenshots: Vec<(String, mpsc::SyncSender<Result<Value, String>>)>,
}

impl DevToolsState {
    pub fn record(&mut self, level: &'static str, message: impl Into<String>) {
        self.record_cat(level, "ui", message);
    }

    pub fn record_cat(&mut self, level: &'static str, category: &'static str, message: impl Into<String>) {
        let msg = message.into();
        let ts_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        if self.events.len() >= 250 {
            self.events.pop_front();
        }
        self.events.push_back(DevEvent {
            ts_ms,
            level,
            message: format!("[{category}] {msg}"),
        });
        crate::logger::append_log(level, category, &msg);
    }

    pub fn events_json(&self) -> Value {
        Value::Array(
            self.events
                .iter()
                .map(|e| json!({ "ts_ms": e.ts_ms, "level": e.level, "message": e.message }))
                .collect(),
        )
    }
}

pub fn save_screenshot_png(path: &Path, ss: &Screenshot) -> Result<Value, String> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("no se pudo crear directorio de captura: {e}"))?;
    }
    let img = image::RgbaImage::from_raw(ss.size.width, ss.size.height, ss.rgba.to_vec())
        .ok_or_else(|| "dimensiones RGBA de captura inválidas".to_string())?;
    img.save_with_format(path, image::ImageFormat::Png)
        .map_err(|e| format!("error guardando PNG: {e}"))?;
    Ok(json!({
        "path": path.to_string_lossy(),
        "width": ss.size.width,
        "height": ss.size.height,
        "scale_factor": ss.scale_factor,
    }))
}

impl AinsucaApp {
    pub(crate) fn ui_snapshot_json(&self) -> Value {
        let playback_state = match self.snap.state {
            PlaybackState::Playing => "playing",
            PlaybackState::Paused => "paused",
            PlaybackState::Stopped => "stopped",
        };
        let is_mobile = self.window_size.width < 700.0;
        let is_narrow = self.window_size.width < 460.0;
        let modal_open = if !self.download_modal_items.is_empty() {
            Some("download_stream")
        } else if self.pending_catalog_download.is_some() {
            Some("download_catalog")
        } else if self.playlist_picker_track.is_some() {
            Some("playlist_picker")
        } else if self.confirm_delete_playlist.is_some() {
            Some("confirm_delete_playlist")
        } else if self.confirm_delete_disliked_uid.is_some() {
            Some("confirm_delete_disliked")
        } else {
            None
        };

        let catalog_counts = self.catalog_data.as_ref().map(|d| {
            json!({
                "tracks": d.tracks.len(),
                "albums": d.albums.len(),
                "artists": d.artists.len(),
                "playlists": d.playlists.len(),
            })
        });

        let lyrics_lines = self
            .lyrics_data
            .as_ref()
            .map(|d| if d.synced { d.cues.len() } else { d.plain_lines.len() })
            .unwrap_or(0);

        json!({
            "version": ainsuca_online::CURRENT_VERSION,
            "window": {
                "width": self.window_size.width,
                "height": self.window_size.height,
                "is_mobile": is_mobile,
                "is_narrow": is_narrow,
            },
            "navigation": {
                "page": format!("{:?}", self.page),
                "prev_page": format!("{:?}", self.prev_page),
                "stage_mode": format!("{:?}", self.stage_mode),
                "queue_tab": format!("{:?}", self.queue_tab),
                "info_drawer_open": self.show_info_drawer,
                "modal_open": modal_open,
            },
            "appearance": {
                "lang": self.ui_settings.language.key(),
                "lang_effective": crate::i18n::current_effective().code(),
                "theme": self.ui_settings.theme_preset.key(),
                "accent": self.ui_settings.accent_preset.key(),
                "card_style": self.ui_settings.card_style.key(),
                "corner_radius": self.ui_settings.corner_radius.key(),
                "font_scale": self.ui_settings.font_scale,
                "backdrop_enabled": self.ui_settings.backdrop_enabled,
                "backdrop_darkness": self.ui_settings.backdrop_darkness,
                "halo_intensity": self.ui_settings.halo_intensity,
            },
            "library": {
                "db_path": self.db_path.to_string_lossy(),
                "folders": self.ui_settings.music_dirs,
                "tracks": self.stats.total_tracks,
                "albums": self.stats.total_albums,
                "artists": self.stats.total_artists,
                "scanning": self.scanning,
                "search_query": self.search_query,
                "playlists_count": self.playlists.len(),
            },
            "playback": {
                "state": playback_state,
                "buffering": self.snap.buffering,
                "buffer_ms": self.snap.buffer_ms,
                "resolving": self.stream_resolving,
                "stream_queue_len": self.stream_queue.len(),
                "stream_queue_idx": self.stream_queue_idx,
                "position_ms": self.snap.position_ms,
                "duration_ms": self.snap.duration_ms,
                "volume": self.volume,
                "muted": self.muted,
                "queue_len": self.queue.len(),
                "now_playing": self.now_playing.as_ref().map(|m| json!({
                    "title": m.title,
                    "artist": m.artist,
                    "album": m.album,
                    "badge": m.badge,
                    "is_live": m.is_live,
                })),
            },
            "streaming": {
                "source": format!("{:?}", self.streaming_source),
                "extra_mode": self.extra_stream_mode,
                "query": self.streaming_query,
                "loading": self.streaming_loading,
                "results_count": self.streaming_items.len(),
                "error": self.streaming_error,
                "catalog_loading": self.catalog_loading,
                "catalog_error": self.catalog_error,
                "catalog_seeds": self.catalog_rec_seeds,
                "catalog_counts": catalog_counts,
            },
            "radio": {
                "category": format!("{:?}", self.radio_category),
                "query": self.radio_query,
                "loading": self.radio_loading,
                "stations_count": self.radio_stations.len(),
                "error": self.radio_error,
            },
            "downloads": {
                "total": self.downloads.len(),
                "active": self.active_download_count(),
                "items": self.downloads.iter().map(|d| json!({
                    "id": d.id,
                    "title": d.item.title,
                    "status": d.status_key(),
                    "bytes_done": d.bytes_done,
                    "bytes_total": d.bytes_total,
                    "indexed": d.indexed,
                })).collect::<Vec<_>>(),
            },
            "lyrics": {
                "loading": self.lyrics_loading,
                "error": self.lyrics_error,
                "lines_count": lyrics_lines,
                "offset_ms": self.lyrics_offset_ms,
                "editing": self.lyrics_editing,
            },
            "updater": {
                "checking": self.update_checking,
                "installing": self.update_installing,
                "status_msg": self.update_status_msg,
                "available": self.update_info.as_ref().map(|u| u.update_available),
                "latest_tag": self.update_info.as_ref().map(|u| u.tag.clone()),
            },
            "taste": {
                "favorites": self.taste_profile.favorite_count,
                "likes": self.taste_profile.liked_count,
                "dislikes": self.taste_profile.disliked_count,
                "skip_on_dislike": self.ui_settings.skip_on_dislike,
                "party_mode_mix": self.ui_settings.party_mode_mix,
            },
            "toast": self.toast,
            "last_error": self.snap.last_error,
            "recent_events_count": self.devtools.events.len(),
        })
    }

    pub(crate) fn handle_devtools_ipc(
        &mut self,
        cmd: &str,
        args: &Value,
        reply: mpsc::SyncSender<Result<Value, String>>,
    ) -> Option<Task<Message>> {
        if cmd == "screenshot" {
            let path = args
                .get("path")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string)
                .unwrap_or_else(|| "/tmp/ainsuca-screenshot.png".to_string());
            self.devtools.pending_screenshots.push((path, reply));
            let task = window::oldest().and_then(window::screenshot).map(Message::ScreenshotCaptured);
            return Some(task);
        }

        let res = self.handle_devtools_sync(cmd, args);
        let _ = reply.send(res.0);
        Some(res.1)
    }

    fn handle_devtools_sync(&mut self, cmd: &str, args: &Value) -> (Result<Value, String>, Task<Message>) {
        match cmd {
            "ui_snapshot" => (Ok(self.ui_snapshot_json()), Task::none()),
            "ui_logs" => {
                let clear = args.get("clear").and_then(Value::as_bool).unwrap_or(false);
                let events = self.devtools.events_json();
                if clear {
                    self.devtools.events.clear();
                }
                (Ok(json!({ "events": events })), Task::none())
            }
            "resize" => {
                let Some(w) = args.get("width").and_then(Value::as_f64) else {
                    return (Err("falta 'width'".into()), Task::none());
                };
                let Some(h) = args.get("height").and_then(Value::as_f64) else {
                    return (Err("falta 'height'".into()), Task::none());
                };
                let w = (w as f32).clamp(320.0, 3840.0);
                let h = (h as f32).clamp(480.0, 2160.0);
                self.window_size = Size::new(w, h);
                self.devtools.record("info", format!("resize {w:.0}x{h:.0}"));
                let t = window::oldest().and_then(move |id| window::resize(id, Size::new(w, h)));
                (Ok(json!({ "width": w, "height": h })), t)
            }
            "set_theme" => {
                let mut tasks = Vec::new();
                if let Some(l) = args.get("lang").and_then(Value::as_str) {
                    tasks.push(self.update(Message::SetLanguage(crate::i18n::LangPref::from_key(l))));
                }
                if let Some(t) = args.get("theme").and_then(Value::as_str) {
                    tasks.push(self.update(Message::SetThemePreset(ThemePreset::from_key(t))));
                }
                if let Some(a) = args.get("accent").and_then(Value::as_str) {
                    tasks.push(self.update(Message::SetAccentPreset(AccentPreset::from_key(a))));
                }
                if let Some(cs) = args.get("card_style").and_then(Value::as_str) {
                    self.ui_settings.card_style = CardStyle::from_key(cs);
                }
                if let Some(cr) = args.get("corner_radius").and_then(Value::as_str) {
                    self.ui_settings.corner_radius = CornerRadius::from_key(cr);
                }
                if let Some(fs) = args.get("font_scale").and_then(Value::as_f64) {
                    self.ui_settings.font_scale = (fs as f32).clamp(0.85, 1.3);
                }
                if let Some(be) = args.get("backdrop_enabled").and_then(Value::as_bool) {
                    self.ui_settings.backdrop_enabled = be;
                }
                if let Some(bd) = args.get("backdrop_darkness").and_then(Value::as_f64) {
                    self.ui_settings.backdrop_darkness = (bd as f32).clamp(0.2, 0.98);
                }
                if let Some(hi) = args.get("halo_intensity").and_then(Value::as_f64) {
                    self.ui_settings.halo_intensity = (hi as f32).clamp(0.0, 2.0);
                }
                self.schedule_settings_save();
                self.devtools.record("info", "set_theme aplicado");
                (Ok(self.ui_snapshot_json()["appearance"].clone()), Task::batch(tasks))
            }
            "ui_action" => {
                let action = args.get("action").and_then(Value::as_str).unwrap_or("");
                self.devtools.record("info", format!("ui_action: {action}"));
                let task = match action {
                    "show_splash" => {
                        self.splash_ticks = 120;
                        Task::none()
                    }
                    "dismiss_splash" => {
                        self.splash_ticks = 0;
                        Task::none()
                    }
                    "check_update" => self.update(Message::CheckForUpdates),
                    "install_update" => self.update(Message::InstallUpdate),
                    "open_explore" => self.update(Message::OpenCatalogExplore),
                    "open_soundcloud" => self.update(Message::OpenSoundCloudMode),
                    "open_ytmusic" => self.update(Message::OpenYtMusicMode),
                    "open_downloads" => self.update(Message::OpenDownloadsQueue),
                    "toggle_info" => self.update(Message::ToggleInfoDrawer),
                    "toggle_skip_dislike" => self.update(Message::ToggleSkipOnDislike),
                    "toggle_party_mode" => self.update(Message::TogglePartyModeMix),
                    "refresh_taste" => self.update(Message::RefreshTaste),
                    "close_modal" => {
                        self.download_modal_items.clear();
                        self.pending_catalog_download = None;
                        self.playlist_picker_track = None;
                        self.confirm_delete_playlist = None;
                        self.confirm_delete_disliked_uid = None;
                        Task::none()
                    }
                    "stage_mode" => {
                        let m = match args.get("mode").and_then(Value::as_str).unwrap_or("cover") {
                            "visuals" | "visuales" => StageMode::Visuals,
                            "lyrics" | "letras" => StageMode::Lyrics,
                            _ => StageMode::Cover,
                        };
                        self.update(Message::SetStageMode(m))
                    }
                    "queue_tab" => {
                        self.page = Page::Queue;
                        self.queue_tab = match args.get("tab").and_then(Value::as_str).unwrap_or("queue") {
                            "playlists" => QueueTab::Playlists,
                            "suggested" | "sugeridas" => QueueTab::Suggested,
                            "downloads" | "descargas" => QueueTab::Downloads,
                            _ => QueueTab::Queue,
                        };
                        Task::none()
                    }
                    "stream_source" => {
                        let src = match args.get("source").and_then(Value::as_str).unwrap_or("musicmp3") {
                            "audius" => StreamingSource::Audius,
                            "hearthis" => StreamingSource::HearThis,
                            "archive" => StreamingSource::Archive,
                            _ => StreamingSource::MusicMp3,
                        };
                        self.extra_stream_mode = 0;
                        self.page = Page::Streaming;
                        self.update(Message::SelectStreamingSource(src))
                    }
                    "radio_category" => {
                        let cat = match args.get("category").and_then(Value::as_str).unwrap_or("colombia") {
                            "somafm" => RadioCategory::SomaFm,
                            "top" | "world" => RadioCategory::TopWorld,
                            "rock" => RadioCategory::Rock,
                            "electronic" | "electronica" => RadioCategory::Electronic,
                            "jazz" => RadioCategory::Jazz,
                            "salsa" => RadioCategory::Salsa,
                            "ambient" => RadioCategory::Ambient,
                            "classical" | "clasica" => RadioCategory::Classical,
                            _ => RadioCategory::Colombia,
                        };
                        self.page = Page::Radio;
                        self.update(Message::SelectRadioCategory(cat))
                    }
                    "search" => {
                        let q = args.get("query").and_then(Value::as_str).unwrap_or("").to_string();
                        self.search_query = q;
                        self.update(Message::SubmitSearch)
                    }
                    "stream_search" => {
                        let q = args.get("query").and_then(Value::as_str).unwrap_or("").to_string();
                        self.streaming_query = q;
                        self.page = Page::Streaming;
                        self.load_streaming();
                        Task::none()
                    }
                    "scan_folders" => {
                        self.start_scan();
                        Task::none()
                    }
                    other => {
                        return (Err(format!("ui_action desconocida: '{other}'")), Task::none());
                    }
                };
                (Ok(self.ui_snapshot_json()), task)
            }
            _ => (Err(format!("comando devtools desconocido: '{cmd}'")), Task::none()),
        }
    }
}
