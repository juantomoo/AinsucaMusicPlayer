use std::path::Path;

use lofty::config::WriteOptions;
use lofty::picture::{MimeType, Picture, PictureType};
use lofty::prelude::{Accessor, TaggedFileExt};
use lofty::probe::Probe;
use lofty::tag::items::Timestamp;
use lofty::tag::{Tag, TagExt};

use crate::error::{LibraryError, Result};

/// Metadatos candidatos para enriquecer un archivo de audio local con `lofty 0.26`.
/// Solo rellena campos vacíos salvo que `overwrite = true`.
#[derive(Debug, Clone, Default)]
pub struct EnrichUpdate {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub genre: Option<String>,
    pub year: Option<u32>,
    pub cover_bytes: Option<Vec<u8>>,
    pub overwrite: bool,
}

#[derive(Debug, Clone, Default)]
pub struct EnrichResult {
    pub changed_fields: Vec<&'static str>,
    pub cover_embedded: bool,
}

pub fn apply_enrichment_tags(path: &Path, upd: &EnrichUpdate) -> Result<EnrichResult> {
    let mut tagged = Probe::open(path)
        .map_err(|e| LibraryError::Io {
            path: path.to_path_buf(),
            source: std::io::Error::other(e.to_string()),
        })?
        .read()
        .map_err(|e| LibraryError::Io {
            path: path.to_path_buf(),
            source: std::io::Error::other(e.to_string()),
        })?;

    if tagged.primary_tag().is_none() {
        let tag_type = tagged.primary_tag_type();
        tagged.insert_tag(Tag::new(tag_type));
    }
    let Some(tag) = tagged.primary_tag_mut() else {
        return Ok(EnrichResult::default());
    };

    let mut res = EnrichResult::default();
    if let Some(ref title) = upd.title
        && !title.trim().is_empty()
        && (upd.overwrite || tag.title().is_none_or(|v| v.trim().is_empty()))
    {
        tag.set_title(title.trim().to_string());
        res.changed_fields.push("title");
    }
    if let Some(ref artist) = upd.artist
        && !artist.trim().is_empty()
        && (upd.overwrite || tag.artist().is_none_or(|v| v.trim().is_empty()))
    {
        tag.set_artist(artist.trim().to_string());
        res.changed_fields.push("artist");
    }
    if let Some(ref album) = upd.album
        && !album.trim().is_empty()
        && (upd.overwrite || tag.album().is_none_or(|v| v.trim().is_empty()))
    {
        tag.set_album(album.trim().to_string());
        res.changed_fields.push("album");
    }
    if let Some(ref genre) = upd.genre
        && !genre.trim().is_empty()
        && (upd.overwrite || tag.genre().is_none_or(|v| v.trim().is_empty()))
    {
        tag.set_genre(genre.trim().to_string());
        res.changed_fields.push("genre");
    }
    if let Some(year) = upd.year
        && (1900..=2100).contains(&year)
        && (upd.overwrite || tag.date().is_none())
    {
        tag.set_date(Timestamp {
            year: year as u16,
            ..Default::default()
        });
        res.changed_fields.push("year");
    }
    if let Some(ref bytes) = upd.cover_bytes
        && bytes.len() > 256
        && (upd.overwrite || tag.pictures().is_empty())
    {
        let mime = if bytes.starts_with(b"\x89PNG") {
            MimeType::Png
        } else if bytes.starts_with(b"RIFF") {
            MimeType::Unknown("image/webp".into())
        } else {
            MimeType::Jpeg
        };
        let pic = Picture::unchecked(bytes.clone())
            .pic_type(PictureType::CoverFront)
            .mime_type(mime)
            .build();
        tag.remove_picture_type(PictureType::CoverFront);
        tag.push_picture(pic);
        res.cover_embedded = true;
    }

    if !res.changed_fields.is_empty() || res.cover_embedded {
        tag.save_to_path(path, WriteOptions::default())
            .map_err(|e| LibraryError::Io {
                path: path.to_path_buf(),
                source: std::io::Error::other(e.to_string()),
            })?;
    }
    Ok(res)
}
