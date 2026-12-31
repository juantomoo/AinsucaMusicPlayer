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

/// Salida inmediata en Fedora/Linux usando `pw-cat` (PipeWire), sin requerir headers `-devel`.
#[cfg(unix)]
pub struct PipeWireCatSink {
    sample_rate: u32,
    channels: u16,
    child: Child,
    stdin: Option<ChildStdin>,
    byte_buf: Vec<u8>,
}

#[cfg(unix)]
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
            .stderr(Stdio::null())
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

#[cfg(unix)]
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

#[cfg(unix)]
impl Drop for PipeWireCatSink {
    fn drop(&mut self) {
        self.stdin.take();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Salida nativa de audio en Windows (WinMM `waveOut`, 16-bit PCM).
/// Funciona en **Windows 7, 8, 8.1, 10 y 11** sin crates externos ni dependencias COM/WinRT.
#[cfg(windows)]
pub struct WinMmSink {
    sample_rate: u32,
    channels: u16,
    hwo: usize,
    buffers: Vec<Vec<u8>>,
    headers: Vec<Box<WaveHdr>>,
    next_buf: usize,
    pending: Vec<u8>,
}

#[cfg(windows)]
#[repr(C, packed)]
struct WaveFormatEx {
    w_format_tag: u16,
    n_channels: u16,
    n_samples_per_sec: u32,
    n_avg_bytes_per_sec: u32,
    n_block_align: u16,
    w_bits_per_sample: u16,
    cb_size: u16,
}

#[cfg(windows)]
#[repr(C)]
struct WaveHdr {
    lp_data: *mut u8,
    dw_buffer_length: u32,
    dw_bytes_recorded: u32,
    dw_user: usize,
    dw_flags: u32,
    dw_loops: u32,
    lp_next: *mut WaveHdr,
    reserved: usize,
}

#[cfg(windows)]
#[link(name = "winmm")]
unsafe extern "system" {
    fn waveOutOpen(
        phwo: *mut usize,
        u_device_id: u32,
        pwfx: *const WaveFormatEx,
        dw_callback: usize,
        dw_instance: usize,
        fdw_open: u32,
    ) -> u32;
    fn waveOutPrepareHeader(hwo: usize, pwh: *mut WaveHdr, cbwh: u32) -> u32;
    fn waveOutUnprepareHeader(hwo: usize, pwh: *mut WaveHdr, cbwh: u32) -> u32;
    fn waveOutWrite(hwo: usize, pwh: *mut WaveHdr, cbwh: u32) -> u32;
    fn waveOutReset(hwo: usize) -> u32;
    fn waveOutClose(hwo: usize) -> u32;
}

#[cfg(windows)]
unsafe impl Send for WinMmSink {}

#[cfg(windows)]
impl WinMmSink {
    const WAVE_MAPPER: u32 = u32::MAX;
    const WAVE_FORMAT_PCM: u16 = 1;
    const WHDR_DONE: u32 = 0x0000_0001;
    const WHDR_PREPARED: u32 = 0x0000_0002;
    const BUF_COUNT: usize = 4;

    pub fn open(sample_rate: u32, channels: u16) -> Result<Self> {
        let block_align = channels * 2; // PCM i16
        let fmt = WaveFormatEx {
            w_format_tag: Self::WAVE_FORMAT_PCM,
            n_channels: channels,
            n_samples_per_sec: sample_rate,
            n_avg_bytes_per_sec: sample_rate * block_align as u32,
            n_block_align: block_align,
            w_bits_per_sample: 16,
            cb_size: 0,
        };
        let mut hwo: usize = 0;
        let rc = unsafe { waveOutOpen(&mut hwo, Self::WAVE_MAPPER, &fmt, 0, 0, 0) };
        if rc != 0 || hwo == 0 {
            return Err(AudioError::Sink(format!(
                "waveOutOpen falló con código WinMM {rc} ({sample_rate} Hz, {channels} ch)"
            )));
        }

        // ~40 ms por buffer × 4 buffers ≈ 160 ms de latencia estable en Win7-Win11.
        let buf_frames = ((sample_rate as usize) / 25).max(512);
        let buf_bytes = buf_frames * block_align as usize;
        let mut buffers = Vec::with_capacity(Self::BUF_COUNT);
        let mut headers = Vec::with_capacity(Self::BUF_COUNT);
        for _ in 0..Self::BUF_COUNT {
            buffers.push(vec![0u8; buf_bytes]);
            headers.push(Box::new(WaveHdr {
                lp_data: std::ptr::null_mut(),
                dw_buffer_length: 0,
                dw_bytes_recorded: 0,
                dw_user: 0,
                dw_flags: Self::WHDR_DONE,
                dw_loops: 0,
                lp_next: std::ptr::null_mut(),
                reserved: 0,
            }));
        }

        Ok(Self {
            sample_rate,
            channels,
            hwo,
            buffers,
            headers,
            next_buf: 0,
            pending: Vec::with_capacity(buf_bytes),
        })
    }

    fn submit_bytes(&mut self, data: &[u8]) -> Result<()> {
        let idx = self.next_buf;
        let hdr_size = std::mem::size_of::<WaveHdr>() as u32;
        let hdr = self.headers[idx].as_mut();

        // Espera a que el controlador libere este buffer si sigue en reproducción.
        // Lectura volátil porque WinMM actualiza `dw_flags` desde otro hilo.
        let mut waited_ms = 0u32;
        while (unsafe { std::ptr::read_volatile(&hdr.dw_flags) } & Self::WHDR_PREPARED) != 0
            && (unsafe { std::ptr::read_volatile(&hdr.dw_flags) } & Self::WHDR_DONE) == 0
        {
            std::thread::sleep(std::time::Duration::from_millis(2));
            waited_ms += 2;
            if waited_ms > 2_000 {
                return Err(AudioError::Sink("timeout esperando buffer WinMM".into()));
            }
        }
        if (hdr.dw_flags & Self::WHDR_PREPARED) != 0 {
            unsafe {
                waveOutUnprepareHeader(self.hwo, hdr, hdr_size);
            }
        }

        let buf = &mut self.buffers[idx];
        let len = data.len().min(buf.len());
        buf[..len].copy_from_slice(&data[..len]);
        hdr.lp_data = buf.as_mut_ptr();
        hdr.dw_buffer_length = len as u32;
        hdr.dw_flags = 0;

        let prep = unsafe { waveOutPrepareHeader(self.hwo, hdr, hdr_size) };
        if prep != 0 {
            return Err(AudioError::Sink(format!("waveOutPrepareHeader falló: {prep}")));
        }
        let wr = unsafe { waveOutWrite(self.hwo, hdr, hdr_size) };
        if wr != 0 {
            unsafe {
                waveOutUnprepareHeader(self.hwo, hdr, hdr_size);
            }
            return Err(AudioError::Sink(format!("waveOutWrite falló: {wr}")));
        }
        self.next_buf = (idx + 1) % Self::BUF_COUNT;
        Ok(())
    }
}

#[cfg(windows)]
impl AudioSink for WinMmSink {
    fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    fn channels(&self) -> u16 {
        self.channels
    }

    fn write_f32(&mut self, samples: &[f32]) -> Result<()> {
        let cap = self.buffers[0].len();
        for &s in samples {
            let clamped = if s.is_finite() { s.clamp(-1.0, 1.0) } else { 0.0 };
            let i = (clamped * 32767.0) as i16;
            self.pending.extend_from_slice(&i.to_le_bytes());
            if self.pending.len() >= cap {
                let chunk = self.pending[..cap].to_vec();
                self.pending.drain(..cap);
                self.submit_bytes(&chunk)?;
            }
        }
        Ok(())
    }

    fn flush(&mut self) -> Result<()> {
        if !self.pending.is_empty() {
            let tail = std::mem::take(&mut self.pending);
            self.submit_bytes(&tail)?;
        }
        Ok(())
    }
}

#[cfg(windows)]
impl Drop for WinMmSink {
    fn drop(&mut self) {
        let hdr_size = std::mem::size_of::<WaveHdr>() as u32;
        unsafe {
            waveOutReset(self.hwo);
            for hdr in &mut self.headers {
                if (hdr.dw_flags & Self::WHDR_PREPARED) != 0 {
                    waveOutUnprepareHeader(self.hwo, hdr.as_mut(), hdr_size);
                }
            }
            waveOutClose(self.hwo);
        }
    }
}

/// Abre la salida de audio predeterminada del sistema operativo actual.
pub fn open_default_sink(sample_rate: u32, channels: u16) -> Result<Box<dyn AudioSink>> {
    #[cfg(unix)]
    {
        return PipeWireCatSink::open(sample_rate, channels)
            .map(|s| Box::new(s) as Box<dyn AudioSink>);
    }
    #[cfg(windows)]
    {
        return WinMmSink::open(sample_rate, channels).map(|s| Box::new(s) as Box<dyn AudioSink>);
    }
    #[cfg(not(any(unix, windows)))]
    {
        Ok(Box::new(NullSink::new(sample_rate, channels)))
    }
}
