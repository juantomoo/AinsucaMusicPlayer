use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use ainsuca_library::extract_cover_bytes;
use ainsuca_online::download_bytes;
use iced::widget::image::Handle;
use image::imageops::{FilterType, blur};

const THUMB_SIZE: u32 = 300;
const BACKDROP_W: u32 = 420;
const BACKDROP_H: u32 = 240;
const MAX_REMOTE_IMAGE_BYTES: usize = 6 * 1024 * 1024;
const MAX_CACHE_ENTRIES: usize = 360;
const RETRY_COOLDOWN: Duration = Duration::from_secs(30);

pub struct CoverRequest {
    pub key: String,
    pub source: CoverSource,
    pub backdrop: bool,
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

/// Caché LRU acotada de portadas y fondos difuminados ambientales en `~/.cache/ainsuca/`.
/// Separa pools local (2 hilos) y remoto (2 hilos) para que URLs lentas nunca bloqueen el disco local.
pub struct CoverCache {
    cache_dir: PathBuf,
    handles: HashMap<String, Handle>,
    order: VecDeque<String>,
    failed_at: HashMap<String, Instant>,
    in_flight: HashSet<String>,
    local_tx: mpsc::Sender<CoverRequest>,
    remote_tx: mpsc::Sender<CoverRequest>,
    res_rx: mpsc::Receiver<CoverResult>,
}

fn spawn_pool(
    name: &str,
    workers: usize,
    cache_dir: PathBuf,
    backdrop_dir: PathBuf,
    res_tx: mpsc::Sender<CoverResult>,
) -> mpsc::Sender<CoverRequest> {
    let (req_tx, req_rx) = mpsc::channel::<CoverRequest>();
    let rx_arc = Arc::new(Mutex::new(req_rx));
    for i in 0..workers {
        let dir = cache_dir.clone();
        let bdir = backdrop_dir.clone();
        let rx = Arc::clone(&rx_arc);
        let tx = res_tx.clone();
        let _ = thread::Builder::new()
            .name(format!("ainsuca-{name}-{i}"))
            .spawn(move || loop {
                let req = {
                    let guard = rx.lock().unwrap_or_else(|e| e.into_inner());
                    guard.recv()
                };
                let Ok(req) = req else { break };
                let handle = if req.backdrop {
                    load_or_build_backdrop(&bdir, &req)
                } else {
                    load_or_build_thumbnail(&dir, &req)
                };
                if tx
                    .send(CoverResult {
                        key: req.key,
                        handle,
                    })
                    .is_err()
                {
                    break;
                }
            });
    }
    req_tx
}

impl CoverCache {
    pub fn new() -> Self {
        let cache_dir = default_cache_dir("covers");
        let backdrop_dir = default_cache_dir("backdrops");
        let _ = fs::create_dir_all(&cache_dir);
        let _ = fs::create_dir_all(&backdrop_dir);
        let (res_tx, res_rx) = mpsc::channel::<CoverResult>();

        let local_tx = spawn_pool("cov-local", 2, cache_dir.clone(), backdrop_dir.clone(), res_tx.clone());
        let remote_tx = spawn_pool("cov-net", 2, cache_dir, backdrop_dir, res_tx);

        Self {
            cache_dir: default_cache_dir("covers"),
            handles: HashMap::new(),
            order: VecDeque::new(),
            failed_at: HashMap::new(),
            in_flight: HashSet::new(),
            local_tx,
            remote_tx,
            res_rx,
        }
    }

    pub fn get(&self, key: &str) -> Option<&Handle> {
        self.handles.get(key)
    }

    /// Devuelve la URL `file://` de la miniatura en caché si ya existe en disco (para MPRIS2 / KDE Plasma / FlexHub).
    pub fn cached_art_url(&self, key: &str) -> Option<String> {
        let thumb_path = self.cache_dir.join(format!("{}.png", fnv1a_hex(key)));
        if thumb_path.is_file() && fs::metadata(&thumb_path).is_ok_and(|m| m.len() > 64) {
            Some(crate::ipc::file_url_from_path(&thumb_path))
        } else {
            None
        }
    }

    fn should_skip(&self, key: &str) -> bool {
        if self.handles.contains_key(key) || self.in_flight.contains(key) {
            return true;
        }
        if let Some(t) = self.failed_at.get(key)
            && t.elapsed() < RETRY_COOLDOWN
        {
            return true;
        }
        false
    }

    fn enqueue(&mut self, req: CoverRequest, remote: bool) {
        if self.should_skip(&req.key) {
            return;
        }
        let key = req.key.clone();
        let tx = if remote {
            &self.remote_tx
        } else {
            &self.local_tx
        };
        if tx.send(req).is_ok() {
            self.in_flight.insert(key);
        }
    }

    pub fn request_local(
        &mut self,
        key: String,
        audio_path: PathBuf,
        external_cover: Option<String>,
    ) {
        self.enqueue(
            CoverRequest {
                key,
                source: CoverSource::Local {
                    audio_path,
                    external_cover,
                },
                backdrop: false,
            },
            false,
        );
    }

    pub fn request_local_backdrop(
        &mut self,
        key: String,
        audio_path: PathBuf,
        external_cover: Option<String>,
    ) {
        self.enqueue(
            CoverRequest {
                key,
                source: CoverSource::Local {
                    audio_path,
                    external_cover,
                },
                backdrop: true,
            },
            false,
        );
    }

    pub fn request_url(&mut self, key: String, url: String) {
        if !url.starts_with("http://") && !url.starts_with("https://") {
            return;
        }
        self.enqueue(
            CoverRequest {
                key,
                source: CoverSource::RemoteUrl(url),
                backdrop: false,
            },
            true,
        );
    }

    pub fn request_url_backdrop(&mut self, key: String, url: String) {
        if !url.starts_with("http://") && !url.starts_with("https://") {
            return;
        }
        self.enqueue(
            CoverRequest {
                key,
                source: CoverSource::RemoteUrl(url),
                backdrop: true,
            },
            true,
        );
    }

    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        while let Ok(res) = self.res_rx.try_recv() {
            self.in_flight.remove(&res.key);
            if let Some(handle) = res.handle {
                self.failed_at.remove(&res.key);
                if self.handles.insert(res.key.clone(), handle).is_none() {
                    self.order.push_back(res.key);
                    while self.order.len() > MAX_CACHE_ENTRIES {
                        if let Some(old) = self.order.pop_front() {
                            self.handles.remove(&old);
                        }
                    }
                }
            } else {
                self.failed_at.insert(res.key, Instant::now());
            }
            changed = true;
        }
        changed
    }
}

fn default_cache_dir(sub: &str) -> PathBuf {
    #[cfg(windows)]
    {
        if let Ok(local) = std::env::var("LOCALAPPDATA")
            && !local.is_empty()
        {
            return PathBuf::from(local).join("Ainsuca").join("cache").join(sub);
        }
    }
    if let Ok(xdg) = std::env::var("XDG_CACHE_HOME")
        && !xdg.is_empty()
    {
        return PathBuf::from(xdg).join("ainsuca").join(sub);
    }
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home).join(".cache/ainsuca").join(sub);
    }
    std::env::temp_dir().join(format!("ainsuca-{sub}"))
}

fn fnv1a_hex(input: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in input.as_bytes() {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

fn fetch_raw_bytes(req: &CoverRequest) -> Option<Vec<u8>> {
    match &req.source {
        CoverSource::Local {
            audio_path,
            external_cover,
        } => extract_cover_bytes(audio_path, external_cover.as_deref()),
        CoverSource::RemoteUrl(url) => download_bytes(url, MAX_REMOTE_IMAGE_BYTES).ok(),
    }
}

fn load_or_build_thumbnail(cache_dir: &Path, req: &CoverRequest) -> Option<Handle> {
    let thumb_path = cache_dir.join(format!("{}.png", fnv1a_hex(&req.key)));
    if thumb_path.is_file() && fs::metadata(&thumb_path).is_ok_and(|m| m.len() > 64) {
        return Some(Handle::from_path(thumb_path));
    }
    let raw = fetch_raw_bytes(req)?;
    let img = image::load_from_memory(&raw).ok()?;
    let thumb = img.resize_to_fill(THUMB_SIZE, THUMB_SIZE, FilterType::Triangle);
    if thumb.save(&thumb_path).is_ok() {
        Some(Handle::from_path(thumb_path))
    } else {
        let rgba = thumb.to_rgba8();
        Some(Handle::from_rgba(rgba.width(), rgba.height(), rgba.into_raw()))
    }
}

/// Genera un fondo ambiental cinematográfico oscuro: recorte panorámico, Gaussian blur y scrim Obsidian profundo.
fn load_or_build_backdrop(backdrop_dir: &Path, req: &CoverRequest) -> Option<Handle> {
    let path = backdrop_dir.join(format!("{}_v2.jpg", fnv1a_hex(&req.key)));
    if path.is_file() && fs::metadata(&path).is_ok_and(|m| m.len() > 64) {
        return Some(Handle::from_path(path));
    }
    let raw = fetch_raw_bytes(req)?;
    let img = image::load_from_memory(&raw).ok()?;
    let cropped = img.resize_to_fill(BACKDROP_W, BACKDROP_H, FilterType::Triangle);
    let mut blurred = blur(&cropped, 18.0);
    for px in blurred.pixels_mut() {
        let r = ((px[0] as f32 * 0.22) + 4.0).clamp(0.0, 255.0) as u8;
        let g = ((px[1] as f32 * 0.20) + 3.0).clamp(0.0, 255.0) as u8;
        let b = ((px[2] as f32 * 0.20) + 3.0).clamp(0.0, 255.0) as u8;
        px[0] = r;
        px[1] = g;
        px[2] = b;
    }
    let rgb = image::DynamicImage::ImageRgba8(blurred).to_rgb8();
    if rgb.save(&path).is_ok() {
        Some(Handle::from_path(path))
    } else {
        let rgba = image::DynamicImage::ImageRgb8(rgb).to_rgba8();
        Some(Handle::from_rgba(rgba.width(), rgba.height(), rgba.into_raw()))
    }
}
