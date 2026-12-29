use std::fs;
use std::path::Path;

use lofty::picture::PictureType;
use lofty::prelude::*;
use lofty::probe::Probe;

/// Extrae bytes de la portada de una pista:
/// 1. Portada embebida (`CoverFront` preferida, luego cualquier otra imagen embebida).
/// 2. Archivo de portada externo en la misma carpeta (`cover_path`).
pub fn extract_cover_bytes(audio_path: &Path, external_cover: Option<&str>) -> Option<Vec<u8>> {
    if let Ok(probe) = Probe::open(audio_path)
        && let Ok(tagged) = probe.read()
        && let Some(tag) = tagged.primary_tag().or_else(|| tagged.first_tag())
    {
        let pics = tag.pictures();
        if let Some(front) = pics
            .iter()
            .find(|p| p.pic_type() == PictureType::CoverFront && !p.data().is_empty())
        {
            return Some(front.data().to_vec());
        }
        if let Some(any_pic) = pics.iter().find(|p| !p.data().is_empty()) {
            return Some(any_pic.data().to_vec());
        }
    }

    if let Some(ext_path) = external_cover {
        const MAX_COVER_BYTES: u64 = 16 * 1024 * 1024;
        let p = Path::new(ext_path);
        if p.is_file()
            && fs::metadata(p).is_ok_and(|m| m.len() > 0 && m.len() <= MAX_COVER_BYTES)
            && let Ok(bytes) = fs::read(p)
            && !bytes.is_empty()
        {
            return Some(bytes);
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn falls_back_to_external_cover_when_audio_missing() {
        let tmp = std::env::temp_dir().join("ainsuca_cover_test.jpg");
        fs::write(&tmp, b"fake-jpeg-bytes").unwrap();
        let bytes = extract_cover_bytes(Path::new("/nonexistent/audio.mp3"), tmp.to_str());
        let _ = fs::remove_file(&tmp);
        assert_eq!(bytes.as_deref(), Some(b"fake-jpeg-bytes".as_slice()));
    }
}
