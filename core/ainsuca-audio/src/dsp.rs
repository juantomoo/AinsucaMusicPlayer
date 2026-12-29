use std::f64::consts::PI;
use std::path::Path;

use ebur128::{EbuR128, Mode};

use crate::decoder::TrackDecoder;
use crate::error::{AudioError, Result};

pub const EQ_BAND_COUNT: usize = 10;
pub const EQ_FREQS_HZ: [f64; EQ_BAND_COUNT] = [
    31.25, 62.5, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0,
];

/// Estándar ReplayGain 2.0 (objetivo de sonoridad integrada).
pub const REPLAYGAIN_REFERENCE_LUFS: f64 = -18.0;

#[derive(Debug, Clone)]
pub struct LoudnessReport {
    pub integrated_lufs: f64,
    pub loudness_range_lu: f64,
    pub true_peak_linear: f64,
    pub true_peak_dbtp: f64,
    pub replaygain_gain_db: f64,
    pub duration_ms: u64,
}

/// Calcula el multiplicador lineal de ReplayGain 2.0 con límite opcional anti-clipping.
pub fn compute_replaygain_multiplier(
    gain_db: f64,
    peak_linear: Option<f64>,
    preamp_db: f64,
    prevent_clipping: bool,
) -> f32 {
    if !gain_db.is_finite() || !preamp_db.is_finite() {
        return 1.0;
    }
    let mut mult = 10.0_f64.powf((gain_db + preamp_db) / 20.0);
    if prevent_clipping
        && let Some(peak) = peak_linear
        && peak.is_finite()
        && peak > 0.0
        && mult * peak > 1.0
    {
        mult = 1.0 / peak;
    }
    if !mult.is_finite() {
        return 1.0;
    }
    mult.clamp(0.0, 4.0) as f32
}

/// Decodifica una pista completa con Symphonia y mide EBU R128 (LUFS integrado, LRA y true peak).
pub fn measure_file_loudness(path: &Path) -> Result<LoudnessReport> {
    let mut decoder = TrackDecoder::open(path)?;
    let sample_rate = decoder.info().sample_rate;
    let channels = decoder.info().channels;

    let mut meter = EbuR128::new(
        channels as u32,
        sample_rate,
        Mode::I | Mode::LRA | Mode::TRUE_PEAK,
    )
    .map_err(|e| AudioError::Loudness(format!("{e:?}")))?;

    let mut total_frames: u64 = 0;
    while let Some(chunk) = decoder.next_chunk()? {
        let ch = chunk.channels as usize;
        if ch == 0 || chunk.channels != channels || chunk.sample_rate != sample_rate {
            continue;
        }
        total_frames += (chunk.samples.len() / ch) as u64;
        meter
            .add_frames_f32(&chunk.samples)
            .map_err(|e| AudioError::Loudness(format!("{e:?}")))?;
    }

    let integrated_lufs = meter
        .loudness_global()
        .map_err(|e| AudioError::Loudness(format!("{e:?}")))?;
    let loudness_range_lu = meter.loudness_range().unwrap_or(0.0);

    let mut max_peak = 0.0_f64;
    for ch in 0..channels as u32 {
        if let Ok(p) = meter.true_peak(ch)
            && p > max_peak
        {
            max_peak = p;
        }
    }
    let true_peak_dbtp = if max_peak > 0.0 {
        20.0 * max_peak.log10()
    } else {
        f64::NEG_INFINITY
    };
    let replaygain_gain_db = if integrated_lufs.is_finite() {
        REPLAYGAIN_REFERENCE_LUFS - integrated_lufs
    } else {
        0.0
    };

    Ok(LoudnessReport {
        integrated_lufs,
        loudness_range_lu,
        true_peak_linear: max_peak,
        true_peak_dbtp,
        replaygain_gain_db,
        duration_ms: total_frames.saturating_mul(1000) / sample_rate.max(1) as u64,
    })
}

#[derive(Debug, Clone, Copy)]
struct BiquadCoeffs {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
}

impl BiquadCoeffs {
    fn peaking(sample_rate: f64, freq_hz: f64, q: f64, gain_db: f64) -> Self {
        let freq = freq_hz.min(sample_rate * 0.48).max(10.0);
        let a = 10.0_f64.powf(gain_db / 40.0);
        let omega = 2.0 * PI * freq / sample_rate;
        let sin_w = omega.sin();
        let cos_w = omega.cos();
        let alpha = sin_w / (2.0 * q);

        let a0 = 1.0 + alpha / a;
        Self {
            b0: (1.0 + alpha * a) / a0,
            b1: (-2.0 * cos_w) / a0,
            b2: (1.0 - alpha * a) / a0,
            a1: (-2.0 * cos_w) / a0,
            a2: (1.0 - alpha / a) / a0,
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct BiquadState {
    z1: f64,
    z2: f64,
}

impl BiquadState {
    #[inline]
    fn process(&mut self, x: f64, c: &BiquadCoeffs) -> f64 {
        // Direct Form II Transposed (buena estabilidad numérica en f64)
        let y = c.b0 * x + self.z1;
        self.z1 = c.b1 * x - c.a1 * y + self.z2;
        self.z2 = c.b2 * x - c.a2 * y;
        y
    }
}

/// Ecualizador gráfico/paramétrico de 10 bandas Biquad (bypass automático si está plano).
#[derive(Debug, Clone)]
pub struct GraphicEq {
    sample_rate: u32,
    channels: usize,
    gains_db: [f32; EQ_BAND_COUNT],
    coeffs: [BiquadCoeffs; EQ_BAND_COUNT],
    states: Vec<[BiquadState; EQ_BAND_COUNT]>,
    active: bool,
}

impl GraphicEq {
    pub fn new(sample_rate: u32, channels: u16) -> Self {
        let ch = channels.max(1) as usize;
        let default_coeffs =
            [BiquadCoeffs::peaking(sample_rate.max(8000) as f64, 1000.0, 1.41, 0.0); EQ_BAND_COUNT];
        let mut eq = Self {
            sample_rate: sample_rate.max(8000),
            channels: ch,
            gains_db: [0.0; EQ_BAND_COUNT],
            coeffs: default_coeffs,
            states: vec![[BiquadState::default(); EQ_BAND_COUNT]; ch],
            active: false,
        };
        eq.recompute();
        eq
    }

    pub fn reconfigure(&mut self, sample_rate: u32, channels: u16) {
        self.sample_rate = sample_rate.max(8000);
        self.channels = channels.max(1) as usize;
        self.states = vec![[BiquadState::default(); EQ_BAND_COUNT]; self.channels];
        self.recompute();
    }

    pub fn set_gains(&mut self, gains_db: [f32; EQ_BAND_COUNT]) {
        for (dst, src) in self.gains_db.iter_mut().zip(gains_db.iter()) {
            *dst = if src.is_finite() {
                src.clamp(-12.0, 12.0)
            } else {
                0.0
            };
        }
        self.recompute();
    }

    pub fn gains(&self) -> &[f32; EQ_BAND_COUNT] {
        &self.gains_db
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    fn recompute(&mut self) {
        self.active = self.gains_db.iter().any(|g| g.abs() > 0.05);
        let sr = self.sample_rate as f64;
        for (i, &freq) in EQ_FREQS_HZ.iter().enumerate() {
            self.coeffs[i] = BiquadCoeffs::peaking(sr, freq, 1.41, self.gains_db[i] as f64);
        }
    }

    /// Procesa PCM entrelazado in-place aplicando ganancia total + EQ (si no está plano) + soft-clip.
    pub fn process_interleaved(&mut self, samples: &mut [f32], gain: f32) {
        let ch = self.channels;
        if !self.active {
            if (gain - 1.0).abs() <= 1e-4 {
                return;
            }
            for s in samples.iter_mut() {
                *s = soft_limit(*s * gain);
            }
            return;
        }

        for frame in samples.chunks_mut(ch) {
            for (c_idx, sample) in frame.iter_mut().enumerate() {
                let mut x = *sample as f64 * gain as f64;
                if !x.is_finite() {
                    x = 0.0;
                }
                for band in 0..EQ_BAND_COUNT {
                    if self.gains_db[band].abs() <= 0.05 {
                        continue;
                    }
                    x = self.states[c_idx][band].process(x, &self.coeffs[band]);
                }
                *sample = soft_limit(x as f32);
            }
        }
    }
}

#[inline]
fn soft_limit(x: f32) -> f32 {
    if !x.is_finite() {
        0.0
    } else if x > 1.0 || x < -1.0 {
        x.tanh()
    } else {
        x
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replaygain_prevents_clipping_when_enabled() {
        let m = compute_replaygain_multiplier(6.0, Some(0.9), 0.0, true);
        assert!((m - (1.0 / 0.9) as f32).abs() < 1e-4);

        let m_no_clip = compute_replaygain_multiplier(6.0, Some(0.9), 0.0, false);
        assert!(m_no_clip > 1.9);
    }

    #[test]
    fn eq_bypass_keeps_signal_bit_exact() {
        let mut eq = GraphicEq::new(48_000, 2);
        let original = vec![0.1_f32, -0.25, 0.5, -0.75];
        let mut buf = original.clone();
        eq.process_interleaved(&mut buf, 1.0);
        assert_eq!(buf, original);
    }

    #[test]
    fn eq_boost_increases_rms_energy() {
        let sr = 48_000;
        let mut eq = GraphicEq::new(sr, 1);
        let mut gains = [0.0; EQ_BAND_COUNT];
        gains[5] = 6.0; // +6 dB en 1 kHz
        eq.set_gains(gains);

        let mut buf: Vec<f32> = (0..4800)
            .map(|n| 0.2 * (2.0 * std::f32::consts::PI * 1000.0 * n as f32 / sr as f32).sin())
            .collect();
        let energy_before: f32 = buf.iter().map(|x| x * x).sum();
        eq.process_interleaved(&mut buf, 1.0);
        let energy_after: f32 = buf.iter().map(|x| x * x).sum();
        assert!(energy_after > energy_before * 2.5);
    }
}
