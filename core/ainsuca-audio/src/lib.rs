pub mod decoder;
pub mod dsp;
pub mod engine;
pub mod error;
pub mod sink;
pub mod stream;
pub mod visualizer;

pub use decoder::{DecodedChunk, StreamInfo, TrackDecoder};
pub use dsp::{
    EQ_BAND_COUNT, EQ_FREQS_HZ, GraphicEq, LoudnessReport, REPLAYGAIN_REFERENCE_LUFS,
    compute_replaygain_multiplier, measure_file_loudness,
};
pub use engine::{EngineCommand, EngineHandle, PlayItem, PlaybackSnapshot, PlaybackState};
pub use error::{AudioError, Result};
#[cfg(unix)]
pub use sink::PipeWireCatSink;
#[cfg(windows)]
pub use sink::WinMmSink;
pub use sink::{AudioSink, NullSink, open_default_sink};
pub use stream::{FfmpegStreamReader, StreamPoll};
pub use visualizer::{SPECTRUM_BARS, SpectrumAnalyzer, VisualizerFrame, WAVE_POINTS};
