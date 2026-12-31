use std::io::Read;
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::decoder::DecodedChunk;
use crate::error::{AudioError, Result};

const STREAM_RATE: u32 = 48_000;
const STREAM_CHANNELS: u16 = 2;
/// ~85 ms de audio por bloque (`4096 frames * 2 ch * 4 bytes = 32768 bytes`).
const CHUNK_FRAMES: usize = 4096;
const CHUNK_BYTES: usize = CHUNK_FRAMES * (STREAM_CHANNELS as usize) * 4;
const CHUNK_MS: u64 = (CHUNK_FRAMES as u64 * 1000) / STREAM_RATE as u64;
/// Capacidad de buffer de lectura en segundo plano (~8.2 segundos de PCM 48 kHz estéreo).
const RING_CHUNKS: usize = 96;
/// Pre-llenado inicial (~425 ms) antes de comenzar a sonar para evitar cortes.
const PREBUFFER_CHUNKS: usize = 5;
const MAX_STDERR_BYTES: usize = 2048;

enum ReaderMsg {
    Chunk(DecodedChunk),
    Eof,
    Error(String),
}

/// Decodifica cualquier stream HTTP/HTTPS (MP3, AAC+, OGG, FLAC, HLS `.m3u8`, Icecast/SHOUTcast)
/// usando `ffmpeg` en un hilo lector con buffer de ~8 s hacia PCM `f32le` estéreo 48 kHz.
/// Captura `stderr` para diagnóstico exacto ante timeouts, HTTP 403/404 o errores TLS.
pub struct FfmpegStreamReader {
    url: String,
    is_live: bool,
    duration_ms: Option<u64>,
    child: Arc<Mutex<Option<Child>>>,
    rx: Option<mpsc::Receiver<ReaderMsg>>,
    reader_thread: Option<JoinHandle<()>>,
    stderr_thread: Option<JoinHandle<()>>,
    stop_flag: Arc<AtomicBool>,
    buffered_chunks: Arc<AtomicUsize>,
    buffering: bool,
    eof_reached: bool,
    frames_decoded: u64,
    stderr_tail: Arc<Mutex<String>>,
}

impl FfmpegStreamReader {
    pub fn open(
        url: &str,
        referer: Option<&str>,
        user_agent: Option<&str>,
        is_live: bool,
        duration_ms: Option<u64>,
        start_ms: u64,
    ) -> Result<Self> {
        let trimmed_url = url.trim();
        if (!trimmed_url.starts_with("http://") && !trimmed_url.starts_with("https://"))
            || trimmed_url.bytes().any(|b| b <= b' ' || b == 0x7f)
        {
            return Err(AudioError::Decode(
                "URL de streaming inválida o esquema no permitido".into(),
            ));
        }

        let ffmpeg_bin = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join(if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" })))
            .filter(|p| p.is_file())
            .unwrap_or_else(|| std::path::PathBuf::from("ffmpeg"));
        let mut cmd = Command::new(ffmpeg_bin);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        cmd.args([
            "-hide_banner",
            "-loglevel",
            "warning",
            "-nostdin",
            "-rw_timeout",
            "15000000",
            "-reconnect",
            "1",
            "-reconnect_streamed",
            "1",
            "-reconnect_on_network_error",
            "1",
            "-reconnect_delay_max",
            "5",
        ]);
        if !is_live && start_ms > 0 {
            let secs = format!("{:.3}", start_ms as f64 / 1000.0);
            cmd.args(["-ss", &secs]);
        }
        if let Some(ref_url) = referer {
            let clean_ref: String = ref_url
                .chars()
                .filter(|&c| c != '\r' && c != '\n' && c != '\0')
                .collect();
            let clean_ref = clean_ref.trim();
            if !clean_ref.is_empty() {
                cmd.args(["-headers", &format!("Referer: {clean_ref}\r\n")]);
            }
        }
        let clean_ua = user_agent
            .map(|s| {
                s.chars()
                    .filter(|&c| c != '\r' && c != '\n' && c != '\0')
                    .collect::<String>()
            })
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "Ainsuca/0.2 (Music Player; Linux)".into());
        cmd.args([
            "-user_agent",
            &clean_ua,
            "-i",
            trimmed_url,
            "-vn",
            "-sn",
            "-dn",
            "-f",
            "f32le",
            "-acodec",
            "pcm_f32le",
            "-ac",
            &STREAM_CHANNELS.to_string(),
            "-ar",
            &STREAM_RATE.to_string(),
            "-",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

        let mut child = cmd
            .spawn()
            .map_err(|e| AudioError::Decode(format!("no se pudo iniciar ffmpeg para streaming: {e}")))?;
        let stdout: ChildStdout = child
            .stdout
            .take()
            .ok_or_else(|| AudioError::Decode("ffmpeg no expuso stdout".into()))?;
        let stderr_pipe = child.stderr.take();

        let stderr_tail = Arc::new(Mutex::new(String::new()));
        let stderr_tail_bg = Arc::clone(&stderr_tail);
        let stderr_thread = stderr_pipe.map(|mut err_r| {
            thread::Builder::new()
                .name("ainsuca-ffmpeg-err".into())
                .spawn(move || {
                    let mut buf = [0u8; 512];
                    while let Ok(n) = err_r.read(&mut buf) {
                        if n == 0 {
                            break;
                        }
                        let chunk = String::from_utf8_lossy(&buf[..n]);
                        if let Ok(mut tail) = stderr_tail_bg.lock() {
                            tail.push_str(&chunk);
                            if tail.len() > MAX_STDERR_BYTES {
                                let cut = tail.len() - MAX_STDERR_BYTES;
                                let mut idx = cut;
                                while idx < tail.len() && !tail.is_char_boundary(idx) {
                                    idx += 1;
                                }
                                tail.drain(..idx);
                            }
                        }
                    }
                })
                .ok()
        }).flatten();

        let child_arc = Arc::new(Mutex::new(Some(child)));
        let stop_flag = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop_flag);
        let buffered_chunks = Arc::new(AtomicUsize::new(0));
        let buffered_bg = Arc::clone(&buffered_chunks);
        let stderr_for_reader = Arc::clone(&stderr_tail);

        let (tx, rx) = mpsc::sync_channel::<ReaderMsg>(RING_CHUNKS);
        let initial_frames = (start_ms * STREAM_RATE as u64) / 1000;

        let reader_thread = thread::Builder::new()
            .name("ainsuca-stream-buf".into())
            .spawn(move || {
                let mut stdout = stdout;
                let mut byte_buf = vec![0u8; CHUNK_BYTES];
                let mut rem_buf = Vec::with_capacity(16);
                let mut frames_total = initial_frames;
                let frame_bytes = (STREAM_CHANNELS as usize) * 4;
                let mut produced_any = false;

                loop {
                    if stop_bg.load(Ordering::Relaxed) {
                        break;
                    }
                    let mut filled = rem_buf.len().min(byte_buf.len());
                    if filled > 0 {
                        byte_buf[..filled].copy_from_slice(&rem_buf[..filled]);
                        rem_buf.clear();
                    }
                    while filled < byte_buf.len() {
                        if stop_bg.load(Ordering::Relaxed) {
                            return;
                        }
                        match stdout.read(&mut byte_buf[filled..]) {
                            Ok(0) => break,
                            Ok(n) => {
                                filled += n;
                                // Entrega rápida al inicio para reducir latencia del primer sonido.
                                if !produced_any && filled >= 8192 {
                                    break;
                                }
                            }
                            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                            Err(e) => {
                                let _ = tx.send(ReaderMsg::Error(format!(
                                    "error leyendo audio remoto: {e}"
                                )));
                                return;
                            }
                        }
                    }
                    let usable = filled - (filled % frame_bytes);
                    if usable < filled {
                        rem_buf.extend_from_slice(&byte_buf[usable..filled]);
                    }
                    if usable == 0 {
                        if !produced_any {
                            let detail = stderr_for_reader
                                .lock()
                                .ok()
                                .map(|s| s.trim().replace('\n', " | "))
                                .filter(|s| !s.is_empty())
                                .unwrap_or_else(|| "el servidor cerró la conexión sin entregar audio".into());
                            let _ = tx.send(ReaderMsg::Error(format!("ffmpeg sin audio: {detail}")));
                        } else {
                            let _ = tx.send(ReaderMsg::Eof);
                        }
                        return;
                    }
                    let mut samples = Vec::with_capacity(usable / 4);
                    for b in byte_buf[..usable].chunks_exact(4) {
                        samples.push(f32::from_le_bytes([b[0], b[1], b[2], b[3]]));
                    }
                    let frames = (samples.len() / STREAM_CHANNELS as usize) as u64;
                    frames_total += frames;
                    produced_any = true;
                    let chunk = DecodedChunk {
                        samples,
                        sample_rate: STREAM_RATE,
                        channels: STREAM_CHANNELS,
                        position_ms: frames_total.saturating_mul(1000) / STREAM_RATE as u64,
                    };
                    buffered_bg.fetch_add(1, Ordering::Relaxed);
                    if tx.send(ReaderMsg::Chunk(chunk)).is_err() {
                        buffered_bg.fetch_sub(1, Ordering::Relaxed);
                        break;
                    }
                }
            })
            .ok();

        Ok(Self {
            url: trimmed_url.to_string(),
            is_live,
            duration_ms,
            child: child_arc,
            rx: Some(rx),
            reader_thread,
            stderr_thread,
            stop_flag,
            buffered_chunks,
            buffering: true,
            eof_reached: false,
            frames_decoded: initial_frames,
            stderr_tail,
        })
    }

    pub fn url(&self) -> &str {
        &self.url
    }

    pub fn sample_rate(&self) -> u32 {
        STREAM_RATE
    }

    pub fn channels(&self) -> u16 {
        STREAM_CHANNELS
    }

    pub fn is_live(&self) -> bool {
        self.is_live
    }

    pub fn duration_ms(&self) -> Option<u64> {
        self.duration_ms
    }

    pub fn position_ms(&self) -> u64 {
        self.frames_decoded.saturating_mul(1000) / STREAM_RATE as u64
    }

    pub fn is_buffering(&self) -> bool {
        self.buffering
    }

    pub fn buffered_ms(&self) -> u64 {
        self.buffered_chunks.load(Ordering::Relaxed) as u64 * CHUNK_MS
    }

    pub fn stderr_summary(&self) -> Option<String> {
        self.stderr_tail
            .lock()
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    }

    /// Intenta obtener el siguiente bloque PCM.
    /// Mientras se llena el pre-buffer inicial (`PREBUFFER_CHUNKS`), devuelve `Ok(Some(silencio mínimo))`?
    /// No: devuelve un estado `buffering` consultable por el motor usando `try_next_chunk` para
    /// mantener vivos los comandos de UI (`Pause`/`Stop`/`Seek`/`Next`) sin bloquear el hilo de audio!
    pub fn poll_chunk(&mut self, wait: Duration) -> Result<StreamPoll> {
        if self.eof_reached {
            return Ok(StreamPoll::Eof);
        }
        let Some(rx) = self.rx.as_ref() else {
            self.eof_reached = true;
            self.buffering = false;
            return Ok(StreamPoll::Eof);
        };
        if self.buffering {
            let queued = self.buffered_chunks.load(Ordering::Relaxed);
            if queued >= PREBUFFER_CHUNKS {
                self.buffering = false;
            } else {
                // Comprueba si el lector ya envió EOF/Error antes de llenar el pre-buffer.
                match rx.recv_timeout(wait) {
                    Ok(ReaderMsg::Chunk(chunk)) => {
                        self.buffered_chunks.fetch_sub(1, Ordering::Relaxed);
                        let frames = (chunk.samples.len() / STREAM_CHANNELS as usize) as u64;
                        self.frames_decoded += frames;
                        // Si ya tenemos suficiente o el stream es corto, arrancamos reproducción.
                        if self.buffered_chunks.load(Ordering::Relaxed) >= PREBUFFER_CHUNKS.saturating_sub(1)
                            || self.frames_decoded >= (STREAM_RATE as u64 / 3)
                        {
                            self.buffering = false;
                        }
                        return Ok(StreamPoll::Chunk(chunk));
                    }
                    Ok(ReaderMsg::Eof) => {
                        self.eof_reached = true;
                        self.buffering = false;
                        return Ok(StreamPoll::Eof);
                    }
                    Ok(ReaderMsg::Error(e)) => {
                        self.eof_reached = true;
                        self.buffering = false;
                        return Err(AudioError::Decode(e));
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => return Ok(StreamPoll::Buffering),
                    Err(mpsc::RecvTimeoutError::Disconnected) => {
                        self.eof_reached = true;
                        self.buffering = false;
                        return Ok(StreamPoll::Eof);
                    }
                }
            }
        }

        match rx.recv_timeout(wait) {
            Ok(ReaderMsg::Chunk(chunk)) => {
                self.buffered_chunks.fetch_sub(1, Ordering::Relaxed);
                let frames = (chunk.samples.len() / STREAM_CHANNELS as usize) as u64;
                self.frames_decoded += frames;
                Ok(StreamPoll::Chunk(chunk))
            }
            Ok(ReaderMsg::Eof) => {
                self.eof_reached = true;
                Ok(StreamPoll::Eof)
            }
            Ok(ReaderMsg::Error(e)) => {
                self.eof_reached = true;
                Err(AudioError::Decode(e))
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                self.buffering = true;
                Ok(StreamPoll::Buffering)
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                self.eof_reached = true;
                Ok(StreamPoll::Eof)
            }
        }
    }

    pub fn next_chunk(&mut self) -> Result<Option<DecodedChunk>> {
        loop {
            match self.poll_chunk(Duration::from_millis(50))? {
                StreamPoll::Chunk(c) => return Ok(Some(c)),
                StreamPoll::Buffering => continue,
                StreamPoll::Eof => return Ok(None),
            }
        }
    }
}

pub enum StreamPoll {
    Chunk(DecodedChunk),
    Buffering,
    Eof,
}

impl Drop for FfmpegStreamReader {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::Relaxed);
        // Soltar el Receiver antes de join(): si el canal acotado está lleno (~8.2 s),
        // cualquier tx.send() bloqueado retorna Err al instante y evita deadlock del motor.
        drop(self.rx.take());
        if let Ok(mut guard) = self.child.lock()
            && let Some(mut c) = guard.take()
        {
            let _ = c.kill();
            let _ = c.wait();
        }
        if let Some(h) = self.reader_thread.take() {
            let _ = h.join();
        }
        if let Some(h) = self.stderr_thread.take() {
            let _ = h.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drop_does_not_deadlock_when_ring_buffer_is_full() {
        let stop_flag = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop_flag);
        let buffered_chunks = Arc::new(AtomicUsize::new(0));
        let buffered_bg = Arc::clone(&buffered_chunks);
        let (tx, rx) = mpsc::sync_channel::<ReaderMsg>(2);
        let (full_tx, full_rx) = mpsc::channel::<()>();

        let reader_thread = thread::spawn(move || {
            for i in 0..10 {
                if stop_bg.load(Ordering::Relaxed) {
                    break;
                }
                if i == 2 {
                    let _ = full_tx.send(());
                }
                let chunk = DecodedChunk {
                    samples: vec![0.0; 16],
                    sample_rate: STREAM_RATE,
                    channels: STREAM_CHANNELS,
                    position_ms: i,
                };
                buffered_bg.fetch_add(1, Ordering::Relaxed);
                if tx.send(ReaderMsg::Chunk(chunk)).is_err() {
                    buffered_bg.fetch_sub(1, Ordering::Relaxed);
                    break;
                }
            }
        });

        // Esperamos a que el hilo esté a punto de bloquearse en el tercer envío con el canal lleno.
        full_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        thread::sleep(Duration::from_millis(25));

        let reader = FfmpegStreamReader {
            url: "https://example.invalid/test.mp3".into(),
            is_live: false,
            duration_ms: None,
            child: Arc::new(Mutex::new(None)),
            rx: Some(rx),
            reader_thread: Some(reader_thread),
            stderr_thread: None,
            stop_flag,
            buffered_chunks,
            buffering: false,
            eof_reached: false,
            frames_decoded: 0,
            stderr_tail: Arc::new(Mutex::new(String::new())),
        };

        let (done_tx, done_rx) = mpsc::channel::<()>();
        thread::spawn(move || {
            drop(reader);
            let _ = done_tx.send(());
        });

        done_rx
            .recv_timeout(Duration::from_secs(1))
            .expect("FfmpegStreamReader::drop deadlocked with full channel!");
    }
}
