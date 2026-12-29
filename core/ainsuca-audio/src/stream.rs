use std::io::Read;
use std::process::{Child, ChildStdout, Command, Stdio};

use crate::decoder::DecodedChunk;
use crate::error::{AudioError, Result};

const STREAM_RATE: u32 = 48_000;
const STREAM_CHANNELS: u16 = 2;
/// ~85 ms de audio por bloque (`4096 frames * 2 ch * 4 bytes = 32768 bytes`).
const CHUNK_BYTES: usize = 4096 * (STREAM_CHANNELS as usize) * 4;

/// Decodifica cualquier stream HTTP/HTTPS (MP3, AAC+, OGG, FLAC, HLS `.m3u8`, Icecast/SHOUTcast)
/// usando `ffmpeg` hacia PCM `f32le` estéreo 48 kHz para pasarlo por el mismo DSP/EQ/PipeWire de Ainsuca.
pub struct FfmpegStreamReader {
    url: String,
    is_live: bool,
    duration_ms: Option<u64>,
    child: Child,
    stdout: Option<ChildStdout>,
    byte_buf: Vec<u8>,
    rem_buf: Vec<u8>,
    frames_decoded: u64,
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

        let mut cmd = Command::new("ffmpeg");
        cmd.args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-nostdin",
            "-rw_timeout",
            "12000000",
        ]);
        if is_live {
            cmd.args([
                "-reconnect",
                "1",
                "-reconnect_streamed",
                "1",
                "-reconnect_delay_max",
                "5",
            ]);
        } else if start_ms > 0 {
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
            .unwrap_or_else(|| "Ainsuca/0.1 (OpenSource Music Player; Linux)".into());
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
        .stderr(Stdio::null());

        let mut child = cmd
            .spawn()
            .map_err(|e| AudioError::Decode(format!("no se pudo iniciar ffmpeg para streaming: {e}")))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| AudioError::Decode("ffmpeg no expuso stdout".into()))?;

        Ok(Self {
            url: trimmed_url.to_string(),
            is_live,
            duration_ms,
            child,
            stdout: Some(stdout),
            byte_buf: vec![0u8; CHUNK_BYTES],
            rem_buf: Vec::with_capacity(16),
            frames_decoded: (start_ms * STREAM_RATE as u64) / 1000,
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

    pub fn next_chunk(&mut self) -> Result<Option<DecodedChunk>> {
        let stdout = self
            .stdout
            .as_mut()
            .ok_or_else(|| AudioError::Decode("stream cerrado".into()))?;
        let mut filled = self.rem_buf.len().min(self.byte_buf.len());
        if filled > 0 {
            self.byte_buf[..filled].copy_from_slice(&self.rem_buf[..filled]);
            self.rem_buf.clear();
        }
        while filled < self.byte_buf.len() {
            match stdout.read(&mut self.byte_buf[filled..]) {
                Ok(0) => break,
                Ok(n) => {
                    filled += n;
                    if filled >= 8192 {
                        break;
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(AudioError::Decode(format!("error leyendo stream: {e}"))),
            }
        }
        let frame_bytes = (STREAM_CHANNELS as usize) * 4;
        let usable = filled - (filled % frame_bytes);
        if usable < filled {
            self.rem_buf.extend_from_slice(&self.byte_buf[usable..filled]);
        }
        if usable == 0 {
            return Ok(None);
        }
        let mut samples = Vec::with_capacity(usable / 4);
        for b in self.byte_buf[..usable].chunks_exact(4) {
            samples.push(f32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        }
        let frames = (samples.len() / STREAM_CHANNELS as usize) as u64;
        self.frames_decoded += frames;

        Ok(Some(DecodedChunk {
            samples,
            sample_rate: STREAM_RATE,
            channels: STREAM_CHANNELS,
            position_ms: self.position_ms(),
        }))
    }
}

impl Drop for FfmpegStreamReader {
    fn drop(&mut self) {
        self.stdout.take();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
