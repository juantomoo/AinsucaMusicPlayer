use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;

use ainsuca_library::extract_cover_bytes;
use ainsuca_online::download_bytes;
use iced::widget::image::Handle;
use image::imageops::FilterType;

const THUMB_SIZE: u32 = 280;
const MAX_REMOTE_IMAGE_BYTES: usize = 4 * 1024 * 1024;

pub struct CoverRequest {
    pub key: String,
    pub source: CoverSource,
}

pub enum CoverSource {
    Local {
        audio_path: PathBuf,
        external_cover: Option<String>,
    },
    RemoteUrl(String),
}

pub struct CoverResult {
    pub key: String,
    pub handle: Option<Handle>,
}

/// Caché de portadas local y remota en memoria + miniaturas PNG en `~/.cache/ainsuca/covers/`.
pub struct CoverCache {
    handles: HashMap<String, Option<Handle>>,
    in_flight: HashSet<String>,
    req_tx: mpsc::Sender<CoverRequest>,
    res_rx: mpsc::Receiver<CoverResult>,
}

impl CoverCache {
    pub fn new() -> Self {
        let cache_dir = default_cover_cache_dir();
        let _ = fs::create_dir_all(&cache_dir);
        let (req_tx, req_rx) = mpsc::channel::<CoverRequest>();
        let (res_tx, res_rx) = mpsc::channel::<CoverResult>();

        // Pool pequeño de 3 hilos para que portadas locales y remotas (Radio/Streaming) nunca se bloqueen entre sí.
        let rx_arc = std::sync::Arc::new(std::sync::Mutex::new(req_rx));
        for i in 0..3 {
            let dir = cache_dir.clone();
            let rx = std::sync::Arc::clone(&rx_arc);
            let tx = res_tx.clone();
            thread::Builder::new()
                .name(format!("ainsuca-cover-{i}"))
                .spawn(move || {
                    loop {
                        let req = {
                            let guard = rx.lock().unwrap();
                            guard.recv()
                        };
                        let Ok(req) = req else { break };
                        let handle = load_or_build_thumbnail(&dir, &req);
                        if tx
                            .send(CoverResult {
                                key: req.key,
                                handle,
                            })
                            .is_err()
                        {
                            break;
                        }
                    }
                })
                .expect("no se pudo iniciar el pool de portadas");
        }

        Self {
            handles: HashMap::new(),
            in_flight: HashSet::new(),
            req_tx,
            res_rx,
        }
    }

    pub fn get(&self, key: &str) -> Option<&Handle> {
        self.handles.get(key).and_then(|opt| opt.as_ref())
    }

    pub fn request_local(
        &mut self,
        key: String,
        audio_path: PathBuf,
        external_cover: Option<String>,
    ) {
        if self.handles.contains_key(&key) || self.in_flight.contains(&key) {
            return;
        }
        self.in_flight.insert(key.clone());
        let _ = self.req_tx.send(CoverRequest {
            key,
            source: CoverSource::Local {
                audio_path,
                external_cover,
            },
        });
    }

    pub fn request_url(&mut self, key: String, url: String) {
        if !url.starts_with("http://") && !url.starts_with("https://") {
            return;
        }
        if self.handles.contains_key(&key) || self.in_flight.contains(&key) {
            return;
        }
        self.in_flight.insert(key.clone());
        let _ = self.req_tx.send(CoverRequest {
            key,
            source: CoverSource::RemoteUrl(url),
        });
    }

    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        while let Ok(res) = self.res_rx.try_recv() {
            self.in_flight.remove(&res.key);
            self.handles.insert(res.key, res.handle);
            changed = true;
        }
        changed
    }
}

fn default_cover_cache_dir() -> PathBuf {
    if let Ok(xdg) = std::env::var("XDG_CACHE_HOME")
        && !xdg.is_empty()
    {
        return PathBuf::from(xdg).join("ainsuca").join("covers");
    }
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home).join(".cache/ainsuca/covers");
    }
    std::env::temp_dir().join("ainsuca-covers")
}

fn fnv1a_hex(input: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in input.as_bytes() {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

fn load_or_build_thumbnail(cache_dir: &Path, req: &CoverRequest) -> Option<Handle> {
    let thumb_path = cache_dir.join(format!("{}.png", fnv1a_hex(&req.key)));
    if thumb_path.is_file() {
        return Some(Handle::from_path(thumb_path));
    }

    let raw = match &req.source {
        CoverSource::Local {
            audio_path,
            external_cover,
        } => extract_cover_bytes(audio_path, external_cover.as_deref())?,
        CoverSource::RemoteUrl(url) => download_bytes(url, MAX_REMOTE_IMAGE_BYTES).ok()?,
    };

    let img = image::load_from_memory(&raw).ok()?;
    let thumb = img.resize_to_fill(THUMB_SIZE, THUMB_SIZE, FilterType::Triangle);
    if thumb.save(&thumb_path).is_ok() {
        Some(Handle::from_path(thumb_path))
    } else {
        let rgba = thumb.to_rgba8();
        Some(Handle::from_rgba(rgba.width(), rgba.height(), rgba.into_raw()))
    }
}
