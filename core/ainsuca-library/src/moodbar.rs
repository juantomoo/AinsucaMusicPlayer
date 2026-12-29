use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{LibraryError, Result};

/// Formato clásico Moodbar (Amarok / Clementine / Strawberry): 1.000 muestras RGB de 8 bits.
pub const MOODBAR_SAMPLES: usize = 1000;
pub const MOODBAR_BYTES: usize = MOODBAR_SAMPLES * 3;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Moodbar {
    /// 1.000 tripletas `[r, g, b]` normalizadas sobre la duración de la pista.
    pub samples: Vec<[u8; 3]>,
}

impl Moodbar {
    /// Decodifica exactamente 3.000 bytes RGB.
    pub fn from_bytes(bytes: &[u8], source_path: &Path) -> Result<Self> {
        if bytes.len() != MOODBAR_BYTES {
            return Err(LibraryError::InvalidMoodbar {
                path: source_path.to_path_buf(),
                expected: MOODBAR_BYTES,
                actual: bytes.len(),
            });
        }
        let samples = bytes
            .chunks_exact(3)
            .map(|c| [c[0], c[1], c[2]])
            .collect();
        Ok(Self { samples })
    }

    pub fn from_path(path: &Path) -> Result<Self> {
        let meta = fs::metadata(path).map_err(|source| LibraryError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        if meta.len() != MOODBAR_BYTES as u64 {
            return Err(LibraryError::InvalidMoodbar {
                path: path.to_path_buf(),
                expected: MOODBAR_BYTES,
                actual: meta.len() as usize,
            });
        }
        let bytes = fs::read(path).map_err(|source| LibraryError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        Self::from_bytes(&bytes, path)
    }

    /// Reduce o interpola las 1.000 muestras a `buckets` columnas RGB promediadas para UI/terminal.
    pub fn downsample(&self, buckets: usize) -> Vec<[u8; 3]> {
        if buckets == 0 || self.samples.is_empty() {
            return Vec::new();
        }
        let len = self.samples.len();
        (0..buckets)
            .map(|i| {
                let start = i * len / buckets;
                let end = ((i + 1) * len / buckets).max(start + 1).min(len);
                let count = (end - start) as u32;
                let (mut r, mut g, mut b) = (0u32, 0u32, 0u32);
                for s in &self.samples[start..end] {
                    r += s[0] as u32;
                    g += s[1] as u32;
                    b += s[2] as u32;
                }
                [(r / count) as u8, (g / count) as u8, (b / count) as u8]
            })
            .collect()
    }

    /// Renderiza una barra de color real (ANSI 24-bit) usando bloques Unicode.
    pub fn render_ansi(&self, width: usize) -> String {
        let colors = self.downsample(width);
        let mut out = String::with_capacity(width * 24 + 8);
        for [r, g, b] in colors {
            out.push_str(&format!("\x1b[38;2;{r};{g};{b}m█"));
        }
        out.push_str("\x1b[0m");
        out
    }
}

/// Busca el archivo `.mood` asociado en la misma carpeta que la pista:
/// 1. `.{stem}.mood` (convención oculta Amarok/Strawberry/Clementine).
/// 2. `{stem}.mood`.
/// 3. Búsqueda insensible a mayúsculas en un mapa precalculado de la carpeta (si se entrega).
pub fn find_sidecar_moodbar(
    audio_path: &Path,
    lower_index: Option<&HashMap<String, PathBuf>>,
) -> Option<PathBuf> {
    let parent = audio_path.parent()?;
    let stem = audio_path.file_stem()?.to_str()?;

    let hidden_name = format!(".{stem}.mood");
    let hidden_path = parent.join(&hidden_name);
    if hidden_path.is_file() {
        return Some(hidden_path);
    }

    let plain_name = format!("{stem}.mood");
    let plain_path = parent.join(&plain_name);
    if plain_path.is_file() {
        return Some(plain_path);
    }

    if let Some(index) = lower_index {
        if let Some(found) = index.get(&hidden_name.to_lowercase()) {
            return Some(found.clone());
        }
        if let Some(found) = index.get(&plain_name.to_lowercase()) {
            return Some(found.clone());
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_3000_byte_moodbar() {
        let mut raw = vec![0u8; MOODBAR_BYTES];
        raw[0] = 255;
        raw[1] = 128;
        raw[2] = 64;
        raw[MOODBAR_BYTES - 3] = 10;
        raw[MOODBAR_BYTES - 2] = 20;
        raw[MOODBAR_BYTES - 1] = 30;

        let mood = Moodbar::from_bytes(&raw, Path::new("test.mood")).unwrap();
        assert_eq!(mood.samples.len(), MOODBAR_SAMPLES);
        assert_eq!(mood.samples[0], [255, 128, 64]);
        assert_eq!(mood.samples[999], [10, 20, 30]);
    }

    #[test]
    fn rejects_wrong_moodbar_size() {
        let err = Moodbar::from_bytes(&[0u8; 42], Path::new("bad.mood")).unwrap_err();
        assert!(err.to_string().contains("3000"));
    }

    #[test]
    fn downsamples_moodbar_cleanly() {
        let mut raw = vec![0u8; MOODBAR_BYTES];
        for i in 0..500 {
            raw[i * 3] = 200;
        }
        for i in 500..1000 {
            raw[i * 3 + 2] = 100;
        }
        let mood = Moodbar::from_bytes(&raw, Path::new("x.mood")).unwrap();
        let ds = mood.downsample(2);
        assert_eq!(ds, vec![[200, 0, 0], [0, 0, 100]]);
    }
}
