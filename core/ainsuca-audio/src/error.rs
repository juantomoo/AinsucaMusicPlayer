use std::path::PathBuf;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AudioError {
    #[error("error abriendo archivo {path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },

    #[error("no se encontró ninguna pista de audio en {0}")]
    NoAudioTrack(PathBuf),

    #[error("error de decodificación: {0}")]
    Decode(String),

    #[error("error de medición EBU R128: {0}")]
    Loudness(String),

    #[error("error de salida de audio: {0}")]
    Sink(String),

    #[error("el hilo del motor de audio no está activo")]
    EngineClosed,
}

pub type Result<T> = std::result::Result<T, AudioError>;
