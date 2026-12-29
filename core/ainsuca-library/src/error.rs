use std::path::PathBuf;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum LibraryError {
    #[error("error de E/S en {path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },

    #[error("error de SQLite: {0}")]
    Sqlite(#[from] rusqlite::Error),

    #[error("archivo moodbar inválido ({path}): se esperaban {expected} bytes y se recibieron {actual}")]
    InvalidMoodbar {
        path: PathBuf,
        expected: usize,
        actual: usize,
    },

    #[error("directorio no existe o no es una carpeta: {0}")]
    InvalidDirectory(PathBuf),

    #[error("no se encontró la pista solicitada: {0}")]
    TrackNotFound(String),
}

pub type Result<T> = std::result::Result<T, LibraryError>;
