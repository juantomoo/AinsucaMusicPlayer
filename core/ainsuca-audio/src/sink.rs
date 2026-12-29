use std::io::Write;
use std::process::{Child, ChildStdin, Command, Stdio};

use crate::error::{AudioError, Result};

/// Interfaz agnóstica de salida PCM `f32` entrelazado.
/// En Fase 1 se añadirán implementaciones nativas `CpalSink` (PipeWire/ALSA/WASAPI/CoreAudio)
/// y `OboeSink` (Android AAudio/OpenSL ES).
pub trait AudioSink: Send {
    fn sample_rate(&self) -> u32;
    fn channels(&self) -> u16;
    fn write_f32(&mut self, samples: &[f32]) -> Result<()>;
    fn flush(&mut self) -> Result<()>;
}

/// Salida silenciosa para pruebas, CI y benchmarks.
#[derive(Debug, Default)]
pub struct NullSink {
    sample_rate: u32,
    channels: u16,
    pub samples_written: u64,
}

impl NullSink {
    pub fn new(sample_rate: u32, channels: u16) -> Self {
        Self {
            sample_rate,
            channels,
            samples_written: 0,
        }
    }
}

impl AudioSink for NullSink {
    fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    fn channels(&self) -> u16 {
        self.channels
    }

    fn write_f32(&mut self, samples: &[f32]) -> Result<()> {
        self.samples_written += samples.len() as u64;
        Ok(())
    }

    fn flush(&mut self) -> Result<()> {
        Ok(())
    }
}

/// Salida inmediata en Fedora Linux usando `pw-cat` (PipeWire), sin requerir headers `-devel`.
pub struct PipeWireCatSink {
    sample_rate: u32,
    channels: u16,
    child: Child,
    stdin: Option<ChildStdin>,
    byte_buf: Vec<u8>,
}

impl PipeWireCatSink {
    pub fn open(sample_rate: u32, channels: u16) -> Result<Self> {
        let mut child = Command::new("pw-cat")
            .args([
                "--playback",
                "--raw",
                "--format",
                "f32",
                "--media-role",
                "Music",
                "--rate",
                &sample_rate.to_string(),
                "--channels",
                &channels.to_string(),
                "--latency",
                "100ms",
                "-",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|e| AudioError::Sink(format!("no se pudo iniciar pw-cat: {e}")))?;

        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| AudioError::Sink("pw-cat no expuso stdin".into()))?;

        Ok(Self {
            sample_rate,
            channels,
            child,
            stdin: Some(stdin),
            byte_buf: Vec::with_capacity(16_384),
        })
    }
}

impl AudioSink for PipeWireCatSink {
    fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    fn channels(&self) -> u16 {
        self.channels
    }

    fn write_f32(&mut self, samples: &[f32]) -> Result<()> {
        let stdin = self
            .stdin
            .as_mut()
            .ok_or_else(|| AudioError::Sink("flujo pw-cat cerrado".into()))?;
        self.byte_buf.clear();
        self.byte_buf.reserve(samples.len() * 4);
        for &s in samples {
            self.byte_buf.extend_from_slice(&s.to_le_bytes());
        }
        stdin
            .write_all(&self.byte_buf)
            .map_err(|e| AudioError::Sink(format!("error escribiendo PCM a pw-cat: {e}")))
    }

    fn flush(&mut self) -> Result<()> {
        if let Some(stdin) = self.stdin.as_mut() {
            stdin
                .flush()
                .map_err(|e| AudioError::Sink(format!("error en flush de pw-cat: {e}")))?;
        }
        Ok(())
    }
}

impl Drop for PipeWireCatSink {
    fn drop(&mut self) {
        self.stdin.take();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
