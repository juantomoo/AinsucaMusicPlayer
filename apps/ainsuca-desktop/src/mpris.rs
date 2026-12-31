#[cfg(not(unix))]
use std::sync::mpsc;

#[cfg(not(unix))]
use crate::ipc::ExternalCmd;

#[derive(Debug, Clone, PartialEq)]
pub struct MprisSnapshot {
    pub playback_status: &'static str, // "Playing" | "Paused" | "Stopped"
    pub loop_status: &'static str,     // "None" | "Track" | "Playlist"
    pub shuffle: bool,
    pub volume: f64,
    pub position_us: i64,
    pub duration_us: Option<i64>,
    pub track_id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub art_url: Option<String>,
    pub can_go_next: bool,
    pub can_go_previous: bool,
    pub can_play: bool,
    pub can_pause: bool,
    pub can_seek: bool,
}

impl Default for MprisSnapshot {
    fn default() -> Self {
        Self {
            playback_status: "Stopped",
            loop_status: "None",
            shuffle: false,
            volume: 0.85,
            position_us: 0,
            duration_us: None,
            track_id: "/org/mpris/MediaPlayer2/TrackList/NoTrack".into(),
            title: String::new(),
            artist: String::new(),
            album: String::new(),
            art_url: None,
            can_go_next: false,
            can_go_previous: false,
            can_play: true,
            can_pause: true,
            can_seek: false,
        }
    }
}

#[cfg(unix)]
mod unix_impl {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex, mpsc};
    use std::thread;

    use zbus::blocking::Connection;
    use zbus::object_server::SignalEmitter;
    use zbus::zvariant::{OwnedObjectPath, OwnedValue, Str};
    use zbus::{fdo, interface};

    use super::MprisSnapshot;
    use crate::ipc::ExternalCmd;

    const MPRIS_BUS_NAME: &str = "org.mpris.MediaPlayer2.ainsuca";
    const MPRIS_OBJECT_PATH: &str = "/org/mpris/MediaPlayer2";

    impl MprisSnapshot {
        fn metadata_map(&self) -> HashMap<String, OwnedValue> {
            let mut map = HashMap::new();
            let tid = OwnedObjectPath::try_from(self.track_id.as_str()).unwrap_or_else(|_| {
                OwnedObjectPath::try_from("/org/mpris/MediaPlayer2/Track/1").expect("static path")
            });
            if let Ok(v) = zbus::zvariant::Value::from(tid.into_inner()).try_to_owned() {
                map.insert("mpris:trackid".to_string(), v);
            }
            if let Some(len) = self.duration_us
                && len > 0
            {
                map.insert("mpris:length".to_string(), OwnedValue::from(len));
            }
            if !self.title.is_empty()
                && let Ok(v) = OwnedValue::try_from(Str::from(self.title.clone()))
            {
                map.insert("xesam:title".to_string(), v);
            }
            if !self.artist.is_empty() {
                let artists = vec![self.artist.clone()];
                if let Ok(v) = OwnedValue::try_from(zbus::zvariant::Value::from(artists)) {
                    map.insert("xesam:artist".to_string(), v);
                }
            }
            if !self.album.is_empty()
                && let Ok(v) = OwnedValue::try_from(Str::from(self.album.clone()))
            {
                map.insert("xesam:album".to_string(), v);
            }
            if let Some(ref url) = self.art_url
                && !url.is_empty()
                && let Ok(v) = OwnedValue::try_from(Str::from(url.clone()))
            {
                map.insert("mpris:artUrl".to_string(), v);
            }
            map
        }
    }

    struct MprisRoot {
        tx: mpsc::Sender<ExternalCmd>,
    }

    #[interface(name = "org.mpris.MediaPlayer2")]
    impl MprisRoot {
        fn raise(&self) {
            let _ = self.tx.send(ExternalCmd::Raise);
        }

        fn quit(&self) {
            let _ = self.tx.send(ExternalCmd::Quit);
        }

        #[zbus(property)]
        fn can_quit(&self) -> bool {
            true
        }

        #[zbus(property)]
        fn can_raise(&self) -> bool {
            true
        }

        #[zbus(property)]
        fn has_track_list(&self) -> bool {
            false
        }

        #[zbus(property)]
        fn identity(&self) -> &str {
            "Ainsuca"
        }

        #[zbus(property)]
        fn desktop_entry(&self) -> &str {
            "ainsuca"
        }

        #[zbus(property)]
        fn supported_uri_schemes(&self) -> Vec<String> {
            vec!["file".into(), "http".into(), "https".into()]
        }

        #[zbus(property)]
        fn supported_mime_types(&self) -> Vec<String> {
            vec![
                "audio/mpeg".into(),
                "audio/flac".into(),
                "audio/ogg".into(),
                "audio/opus".into(),
                "audio/mp4".into(),
                "audio/wav".into(),
                "audio/aac".into(),
            ]
        }
    }

    struct MprisPlayer {
        state: Arc<Mutex<MprisSnapshot>>,
        tx: mpsc::Sender<ExternalCmd>,
    }

    #[interface(name = "org.mpris.MediaPlayer2.Player")]
    impl MprisPlayer {
        fn next(&self) {
            let _ = self.tx.send(ExternalCmd::Next);
        }

        fn previous(&self) {
            let _ = self.tx.send(ExternalCmd::Prev);
        }

        fn pause(&self) {
            let _ = self.tx.send(ExternalCmd::Pause);
        }

        fn play_pause(&self) {
            let _ = self.tx.send(ExternalCmd::PlayPause);
        }

        fn stop(&self) {
            let _ = self.tx.send(ExternalCmd::Stop);
        }

        fn play(&self) {
            let _ = self.tx.send(ExternalCmd::Play);
        }

        fn seek(&self, offset: i64) {
            let _ = self.tx.send(ExternalCmd::SeekRelativeUs(offset));
        }

        fn set_position(&self, _track_id: OwnedObjectPath, position: i64) {
            let ms = (position.max(0) / 1000) as u64;
            let _ = self.tx.send(ExternalCmd::SetPositionMs(ms));
        }

        fn open_uri(&self, uri: String) {
            let _ = self.tx.send(ExternalCmd::OpenUri(uri));
        }

        #[zbus(signal)]
        async fn seeked(emitter: &SignalEmitter<'_>, position: i64) -> zbus::Result<()>;

        #[zbus(property)]
        fn playback_status(&self) -> String {
            self.state
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .playback_status
                .to_string()
        }

        #[zbus(property)]
        fn loop_status(&self) -> String {
            self.state
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .loop_status
                .to_string()
        }

        #[zbus(property)]
        fn set_loop_status(&self, value: String) -> fdo::Result<()> {
            let _ = self.tx.send(ExternalCmd::SetLoopStatus(value));
            Ok(())
        }

        #[zbus(property)]
        fn rate(&self) -> f64 {
            1.0
        }

        #[zbus(property)]
        fn set_rate(&self, _value: f64) -> fdo::Result<()> {
            Ok(())
        }

        #[zbus(property)]
        fn shuffle(&self) -> bool {
            self.state
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .shuffle
        }

        #[zbus(property)]
        fn set_shuffle(&self, value: bool) -> fdo::Result<()> {
            let _ = self.tx.send(ExternalCmd::SetShuffle(value));
            Ok(())
        }

        #[zbus(property)]
        fn metadata(&self) -> HashMap<String, OwnedValue> {
            self.state
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .metadata_map()
        }

        #[zbus(property)]
        fn volume(&self) -> f64 {
            self.state
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .volume
        }

        #[zbus(property)]
        fn set_volume(&self, value: f64) -> fdo::Result<()> {
            if value.is_finite() {
                let _ = self.tx.send(ExternalCmd::SetVolume(value.clamp(0.0, 1.5) as f32));
            }
            Ok(())
        }

        #[zbus(property(emits_changed_signal = "false"))]
        fn position(&self) -> i64 {
            self.state
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .position_us
        }

        #[zbus(property)]
        fn minimum_rate(&self) -> f64 {
            1.0
        }

        #[zbus(property)]
        fn maximum_rate(&self) -> f64 {
            1.0
        }

        #[zbus(property)]
        fn can_go_next(&self) -> bool {
            self.state
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .can_go_next
        }

        #[zbus(property)]
        fn can_go_previous(&self) -> bool {
            self.state
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .can_go_previous
        }

        #[zbus(property)]
        fn can_play(&self) -> bool {
            self.state
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .can_play
        }

        #[zbus(property)]
        fn can_pause(&self) -> bool {
            self.state
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .can_pause
        }

        #[zbus(property)]
        fn can_seek(&self) -> bool {
            self.state
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .can_seek
        }

        #[zbus(property)]
        fn can_control(&self) -> bool {
            true
        }
    }

    enum MprisUpdate {
        State(Box<MprisSnapshot>),
        Seeked(i64),
    }

    pub struct MprisHandle {
        state: Arc<Mutex<MprisSnapshot>>,
        update_tx: mpsc::Sender<MprisUpdate>,
        last_emitted: MprisSnapshot,
    }

    impl MprisHandle {
        pub fn spawn(cmd_tx: mpsc::Sender<ExternalCmd>) -> Option<Self> {
            let state = Arc::new(Mutex::new(MprisSnapshot::default()));
            let (update_tx, update_rx) = mpsc::channel::<MprisUpdate>();
            let state_thread = Arc::clone(&state);

            let _ = thread::Builder::new()
                .name("ainsuca-mpris".into())
                .spawn(move || {
                    let conn = match zbus::blocking::connection::Builder::session() {
                        Ok(b) => b
                            .name(MPRIS_BUS_NAME)
                            .and_then(|b| {
                                b.serve_at(MPRIS_OBJECT_PATH, MprisRoot { tx: cmd_tx.clone() })
                            })
                            .and_then(|b| {
                                b.serve_at(
                                    MPRIS_OBJECT_PATH,
                                    MprisPlayer {
                                        state: Arc::clone(&state_thread),
                                        tx: cmd_tx,
                                    },
                                )
                            })
                            .and_then(|b| b.build()),
                        Err(_) => return,
                    };
                    let Ok(conn) = conn else {
                        return;
                    };
                    run_signal_loop(&conn, update_rx);
                });

            Some(Self {
                state,
                update_tx,
                last_emitted: MprisSnapshot::default(),
            })
        }

        pub fn update(&mut self, next: MprisSnapshot) {
            {
                let mut g = self.state.lock().unwrap_or_else(|e| e.into_inner());
                g.position_us = next.position_us;
            }
            let changed_meta = next.playback_status != self.last_emitted.playback_status
                || next.loop_status != self.last_emitted.loop_status
                || next.shuffle != self.last_emitted.shuffle
                || (next.volume - self.last_emitted.volume).abs() > 0.005
                || next.duration_us != self.last_emitted.duration_us
                || next.track_id != self.last_emitted.track_id
                || next.title != self.last_emitted.title
                || next.artist != self.last_emitted.artist
                || next.album != self.last_emitted.album
                || next.art_url != self.last_emitted.art_url
                || next.can_go_next != self.last_emitted.can_go_next
                || next.can_go_previous != self.last_emitted.can_go_previous
                || next.can_seek != self.last_emitted.can_seek;

            if changed_meta {
                {
                    let mut g = self.state.lock().unwrap_or_else(|e| e.into_inner());
                    *g = next.clone();
                }
                self.last_emitted = next.clone();
                let _ = self.update_tx.send(MprisUpdate::State(Box::new(next)));
            }
        }

        pub fn emit_seeked(&self, position_ms: u64) {
            let pos_us = (position_ms as i64).saturating_mul(1000);
            {
                let mut g = self.state.lock().unwrap_or_else(|e| e.into_inner());
                g.position_us = pos_us;
            }
            let _ = self.update_tx.send(MprisUpdate::Seeked(pos_us));
        }
    }

    fn run_signal_loop(conn: &Connection, rx: mpsc::Receiver<MprisUpdate>) {
        let Ok(iface_ref) = conn
            .object_server()
            .interface::<_, MprisPlayer>(MPRIS_OBJECT_PATH)
        else {
            return;
        };
        let mut prev = MprisSnapshot::default();
        while let Ok(msg) = rx.recv() {
            let emitter = iface_ref.signal_emitter();
            match msg {
                MprisUpdate::State(next) => {
                    let next = *next;
                    let res = zbus::block_on(async {
                        let player = iface_ref.get();
                        if next.playback_status != prev.playback_status {
                            let _ = player.playback_status_changed(emitter).await;
                        }
                        if next.loop_status != prev.loop_status {
                            let _ = player.loop_status_changed(emitter).await;
                        }
                        if next.shuffle != prev.shuffle {
                            let _ = player.shuffle_changed(emitter).await;
                        }
                        if (next.volume - prev.volume).abs() > 0.005 {
                            let _ = player.volume_changed(emitter).await;
                        }
                        if next.track_id != prev.track_id
                            || next.title != prev.title
                            || next.artist != prev.artist
                            || next.album != prev.album
                            || next.art_url != prev.art_url
                            || next.duration_us != prev.duration_us
                        {
                            let _ = player.metadata_changed(emitter).await;
                        }
                        if next.can_go_next != prev.can_go_next {
                            let _ = player.can_go_next_changed(emitter).await;
                        }
                        if next.can_go_previous != prev.can_go_previous {
                            let _ = player.can_go_previous_changed(emitter).await;
                        }
                        if next.can_seek != prev.can_seek {
                            let _ = player.can_seek_changed(emitter).await;
                        }
                    });
                    let _ = res;
                    prev = next;
                }
                MprisUpdate::Seeked(pos_us) => {
                    let _ = zbus::block_on(MprisPlayer::seeked(emitter, pos_us));
                }
            }
        }
    }
}

#[cfg(unix)]
pub use unix_impl::MprisHandle;

#[cfg(not(unix))]
pub struct MprisHandle;

#[cfg(not(unix))]
impl MprisHandle {
    pub fn spawn(_cmd_tx: mpsc::Sender<ExternalCmd>) -> Option<Self> {
        None
    }

    pub fn update(&mut self, _next: MprisSnapshot) {}

    pub fn emit_seeked(&self, _position_ms: u64) {}
}
