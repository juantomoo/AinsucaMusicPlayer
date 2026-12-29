use std::f32::consts::PI;

pub const SPECTRUM_BARS: usize = 32;
pub const WAVE_POINTS: usize = 96;

/// Foto instantánea real del audio en reproducción (espectro logarítmico + osciloscopio + pico).
#[derive(Debug, Clone)]
pub struct VisualizerFrame {
    /// 32 bandas normalizadas `0.0..=1.0` (~45 Hz a ~16 kHz, escala perceptual).
    pub bars: [f32; SPECTRUM_BARS],
    /// 96 muestras mono normalizadas `-1.0..=1.0` para osciloscopio / anillo reactivo.
    pub wave: [f32; WAVE_POINTS],
    pub peak: f32,
}

impl Default for VisualizerFrame {
    fn default() -> Self {
        Self {
            bars: [0.0; SPECTRUM_BARS],
            wave: [0.0; WAVE_POINTS],
            peak: 0.0,
        }
    }
}

/// Analizador en tiempo real ligero (banco de filtros Goertzel + suavizado exponencial),
/// sin dependencias externas ni asignaciones en cada bloque de audio.
pub struct SpectrumAnalyzer {
    mono_buf: Vec<f32>,
    smoothed: [f32; SPECTRUM_BARS],
    freqs: [f32; SPECTRUM_BARS],
}

impl SpectrumAnalyzer {
    pub fn new() -> Self {
        let mut freqs = [0.0_f32; SPECTRUM_BARS];
        let min_f = 45.0_f32;
        let max_f = 15_500.0_f32;
        let ratio = (max_f / min_f).powf(1.0 / (SPECTRUM_BARS as f32 - 1.0));
        for (i, f) in freqs.iter_mut().enumerate() {
            *f = min_f * ratio.powi(i as i32);
        }
        Self {
            mono_buf: Vec::with_capacity(512),
            smoothed: [0.0; SPECTRUM_BARS],
            freqs,
        }
    }

    pub fn analyze_interleaved(
        &mut self,
        samples: &[f32],
        channels: u16,
        sample_rate: u32,
    ) -> VisualizerFrame {
        let ch = channels.max(1) as usize;
        let frames = samples.len() / ch;
        if frames == 0 || sample_rate == 0 {
            return VisualizerFrame::default();
        }

        // Extraer hasta 512 muestras mono del final del bloque (latencia mínima).
        let take = frames.min(512);
        let start_frame = frames - take;
        self.mono_buf.clear();
        let mut peak = 0.0_f32;
        for f in start_frame..frames {
            let base = f * ch;
            let mut sum = 0.0_f32;
            for c in 0..ch {
                sum += samples[base + c];
            }
            let mono = if sum.is_finite() {
                sum / ch as f32
            } else {
                0.0
            };
            let a = mono.abs();
            if a > peak {
                peak = a;
            }
            self.mono_buf.push(mono);
        }

        let n = self.mono_buf.len();
        let sr = sample_rate as f32;
        let mut bars = [0.0_f32; SPECTRUM_BARS];

        // Evaluar 32 bandas logarítmicas con Goertzel y ventana Hann.
        for (i, &freq) in self.freqs.iter().enumerate() {
            if freq >= sr * 0.48 {
                bars[i] = self.smoothed[i] * 0.85;
                continue;
            }
            let omega = 2.0 * PI * freq / sr;
            let coeff = 2.0 * omega.cos();
            let mut q1 = 0.0_f32;
            let mut q2 = 0.0_f32;
            let denom = (n.saturating_sub(1)).max(1) as f32;
            for (k, &s) in self.mono_buf.iter().enumerate() {
                let win = 0.5 * (1.0 - (2.0 * PI * k as f32 / denom).cos());
                let q0 = coeff * q1 - q2 + s * win;
                q2 = q1;
                q1 = q0;
            }
            let power = (q1 * q1 + q2 * q2 - q1 * q2 * coeff).max(0.0);
            let mag = power.sqrt() / (n as f32 * 0.28).max(1.0);
            // Compensación suave de agudos + compresión logarítmica para lectura visual natural.
            let tilt = 1.0 + (i as f32 / SPECTRUM_BARS as f32) * 1.4;
            let level = (1.0 + (mag * tilt * 10.0)).ln() / 2.6;
            let clamped = if level.is_finite() {
                level.clamp(0.0, 1.0)
            } else {
                0.0
            };
            let prev = if self.smoothed[i].is_finite() {
                self.smoothed[i]
            } else {
                0.0
            };
            let next = if clamped > prev {
                prev * 0.35 + clamped * 0.65
            } else {
                prev * 0.78 + clamped * 0.22
            };
            self.smoothed[i] = next;
            bars[i] = next;
        }

        let mut wave = [0.0_f32; WAVE_POINTS];
        for (i, dst) in wave.iter_mut().enumerate() {
            let idx = (i * n) / WAVE_POINTS;
            *dst = self.mono_buf.get(idx).copied().unwrap_or(0.0).clamp(-1.0, 1.0);
        }

        VisualizerFrame {
            bars,
            wave,
            peak: peak.clamp(0.0, 1.0),
        }
    }
}

impl Default for SpectrumAnalyzer {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_1khz_tone_in_mid_spectrum() {
        let sr = 48_000;
        let samples: Vec<f32> = (0..1024)
            .map(|n| 0.7 * (2.0 * PI * 1000.0 * n as f32 / sr as f32).sin())
            .collect();
        let mut an = SpectrumAnalyzer::new();
        let frame = an.analyze_interleaved(&samples, 1, sr);
        assert!(frame.peak > 0.6);
        let max_bar = frame.bars.iter().copied().fold(0.0_f32, f32::max);
        assert!(max_bar > 0.25);
    }
}
