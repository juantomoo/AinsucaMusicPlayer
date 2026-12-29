use std::fs::File;
use std::path::{Path, PathBuf};

use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::codecs::CodecParameters;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::units::{Time, Timestamp};

use crate::error::{AudioError, Result};

#[derive(Debug, Clone)]
pub struct StreamInfo {
    pub path: PathBuf,
    pub sample_rate: u32,
    pub channels: u16,
    pub duration_ms: Option<u64>,
    pub codec: String,
}

#[derive(Debug)]
pub struct DecodedChunk {
    /// Muestras PCM `f32` entrelazadas (`frames * channels`).
    pub samples: Vec<f32>,
    pub sample_rate: u32,
    pub channels: u16,
    pub position_ms: u64,
}

pub struct TrackDecoder {
    info: StreamInfo,
    format: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track_id: u32,
    frames_decoded: u64,
}

impl TrackDecoder {
    pub fn open(path: &Path) -> Result<Self> {
        let file = File::open(path).map_err(|source| AudioError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        let mss = MediaSourceStream::new(Box::new(file), Default::default());

        let mut hint = Hint::new();
        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            hint.with_extension(ext);
        }

        let probed = symphonia::default::get_probe()
            .probe(&hint, mss, FormatOptions::default(), MetadataOptions::default())
            .map_err(|e| AudioError::Decode(e.to_string()))?;

        let track = probed
            .default_track(TrackType::Audio)
            .ok_or_else(|| AudioError::NoAudioTrack(path.to_path_buf()))?;

        let track_id = track.id;
        let codec_params = track
            .codec_params
            .as_ref()
            .ok_or_else(|| AudioError::NoAudioTrack(path.to_path_buf()))?;

        let audio_params = match codec_params {
            CodecParameters::Audio(a) => a,
            _ => return Err(AudioError::NoAudioTrack(path.to_path_buf())),
        };

        let sample_rate = audio_params
            .sample_rate
            .ok_or_else(|| AudioError::Decode("frecuencia de muestreo desconocida".into()))?;
        let channels = audio_params
            .channels
            .as_ref()
            .map(|c| c.count() as u16)
            .unwrap_or(2);

        let duration_ms = track.num_frames.and_then(|frames| {
            track.time_base.and_then(|tb| {
                tb.calc_time(Timestamp::new(frames as i64))
                    .map(|t| t.as_millis().max(0) as u64)
            })
        });
        let codec = format!("{:?}", audio_params.codec);

        let decoder = symphonia::default::get_codecs()
            .make_audio_decoder(audio_params, &AudioDecoderOptions::default())
            .map_err(|e| AudioError::Decode(e.to_string()))?;

        let info = StreamInfo {
            path: path.to_path_buf(),
            sample_rate,
            channels,
            duration_ms,
            codec,
        };

        Ok(Self {
            info,
            format: probed,
            decoder,
            track_id,
            frames_decoded: 0,
        })
    }

    pub fn info(&self) -> &StreamInfo {
        &self.info
    }

    pub fn position_ms(&self) -> u64 {
        if self.info.sample_rate == 0 {
            0
        } else {
            self.frames_decoded.saturating_mul(1000) / self.info.sample_rate as u64
        }
    }

    pub fn seek_to_ms(&mut self, target_ms: u64) -> Result<()> {
        let time = Time::try_new(
            (target_ms / 1000) as i64,
            ((target_ms % 1000) * 1_000_000) as u32,
        )
        .ok_or_else(|| AudioError::Decode("marca de tiempo inválida".into()))?;
        let seeked = self
            .format
            .seek(
                SeekMode::Accurate,
                SeekTo::Time {
                    time,
                    track_id: Some(self.track_id),
                },
            )
            .map_err(|e| AudioError::Decode(format!("error al buscar posición: {e}")))?;
        self.decoder.reset();
        let actual_ms = self
            .format
            .default_track(TrackType::Audio)
            .and_then(|t| t.time_base)
            .and_then(|tb| tb.calc_time(seeked.actual_ts))
            .map(|t| t.as_millis().max(0) as u64)
            .unwrap_or(target_ms);
        self.frames_decoded = (actual_ms * self.info.sample_rate as u64) / 1000;
        Ok(())
    }

    /// Devuelve el siguiente bloque PCM `f32` entrelazado, o `Ok(None)` al llegar al EOF.
    pub fn next_chunk(&mut self) -> Result<Option<DecodedChunk>> {
        const MAX_CONSECUTIVE_ERRS: u32 = 128;
        let mut consecutive_errs = 0u32;
        let mut consecutive_resets = 0u32;
        loop {
            let packet = match self.format.next_packet() {
                Ok(Some(pkt)) => pkt,
                Ok(None) => return Ok(None),
                Err(SymphoniaError::ResetRequired) => {
                    consecutive_resets += 1;
                    if consecutive_resets > MAX_CONSECUTIVE_ERRS {
                        return Err(AudioError::Decode("demasiados reinicios de flujo".into()));
                    }
                    self.decoder.reset();
                    continue;
                }
                Err(SymphoniaError::IoError(err))
                    if err.kind() == std::io::ErrorKind::UnexpectedEof =>
                {
                    return Ok(None);
                }
                Err(err) => return Err(AudioError::Decode(err.to_string())),
            };

            if packet.track_id != self.track_id {
                continue;
            }

            let decoded = match self.decoder.decode(&packet) {
                Ok(buf) => {
                    consecutive_errs = 0;
                    consecutive_resets = 0;
                    buf
                }
                Err(SymphoniaError::DecodeError(msg)) => {
                    consecutive_errs += 1;
                    if consecutive_errs > MAX_CONSECUTIVE_ERRS {
                        return Err(AudioError::Decode(format!(
                            "archivo corrupto o ilegible: {msg}"
                        )));
                    }
                    continue;
                }
                Err(SymphoniaError::IoError(err)) => {
                    consecutive_errs += 1;
                    if consecutive_errs > MAX_CONSECUTIVE_ERRS {
                        return Err(AudioError::Decode(format!(
                            "errores de lectura repetidos: {err}"
                        )));
                    }
                    continue;
                }
                Err(err) => return Err(AudioError::Decode(err.to_string())),
            };

            let spec = decoded.spec();
            let sample_rate = spec.rate();
            let channels = spec.channels().count() as u16;
            let mut samples = Vec::new();
            decoded.copy_to_vec_interleaved::<f32>(&mut samples);

            let frames = if channels > 0 {
                (samples.len() / channels as usize) as u64
            } else {
                0
            };
            self.frames_decoded += frames;

            if samples.is_empty() {
                continue;
            }

            return Ok(Some(DecodedChunk {
                samples,
                sample_rate,
                channels,
                position_ms: self.position_ms(),
            }));
        }
    }
}
