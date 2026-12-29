use serde::{Deserialize, Serialize};

use crate::http::{get_json, url_encode};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RichMediaInfo {
    pub artist_name: String,
    pub artist_image_url: Option<String>,
    pub artist_bio: Option<String>,
    pub artist_source: Option<String>,
    pub album_title: String,
    pub album_cover_url: Option<String>,
    pub album_summary: Option<String>,
    pub album_source: Option<String>,
}

#[derive(Debug, Deserialize)]
struct DeezerArtistResp {
    data: Option<Vec<DeezerArtist>>,
}

#[derive(Debug, Deserialize)]
struct DeezerArtist {
    picture_xl: Option<String>,
    picture_big: Option<String>,
}

#[derive(Debug, Deserialize)]
struct DeezerAlbumResp {
    data: Option<Vec<DeezerAlbum>>,
}

#[derive(Debug, Deserialize)]
struct DeezerAlbum {
    cover_xl: Option<String>,
    cover_big: Option<String>,
}

#[derive(Debug, Deserialize)]
struct WikiSummary {
    extract: Option<String>,
    thumbnail: Option<WikiImage>,
    originalimage: Option<WikiImage>,
}

#[derive(Debug, Deserialize)]
struct WikiImage {
    source: Option<String>,
}

#[derive(Debug, Deserialize)]
struct WikiSearchResp {
    query: Option<WikiSearchQuery>,
}

#[derive(Debug, Deserialize)]
struct WikiSearchQuery {
    search: Option<Vec<WikiSearchHit>>,
}

#[derive(Debug, Deserialize)]
struct WikiSearchHit {
    title: String,
}

fn clean_name(s: &str) -> String {
    let base = s.split(" · ").next().unwrap_or(s);
    base.split(['(', '[']).next().unwrap_or(base).trim().to_string()
}

fn fetch_deezer_artist_image(artist: &str) -> Option<String> {
    let url = format!(
        "https://api.deezer.com/search/artist?q={}&limit=1",
        url_encode(artist)
    );
    let resp: DeezerArtistResp = get_json(&url).ok()?;
    let a = resp.data?.into_iter().next()?;
    a.picture_xl
        .or(a.picture_big)
        .filter(|u| u.starts_with("http"))
}

fn fetch_deezer_album_cover(artist: &str, album: &str) -> Option<String> {
    let q = format!("{artist} {album}");
    let url = format!(
        "https://api.deezer.com/search/album?q={}&limit=1",
        url_encode(&q)
    );
    let resp: DeezerAlbumResp = get_json(&url).ok()?;
    let a = resp.data?.into_iter().next()?;
    a.cover_xl
        .or(a.cover_big)
        .filter(|u| u.starts_with("http"))
}

fn fetch_wiki_summary_direct(lang: &str, title: &str) -> Option<(String, Option<String>, String)> {
    let slug = title.trim().replace(' ', "_");
    let direct_url = format!(
        "https://{lang}.wikipedia.org/api/rest_v1/page/summary/{}",
        url_encode(&slug)
    );
    let sum = get_json::<WikiSummary>(&direct_url).ok()?;
    let extract = sum.extract.filter(|e| e.trim().len() > 60)?;
    let lower = extract.to_lowercase();
    if lower.contains("puede referirse a") || lower.contains("may refer to") {
        return None;
    }
    let img = sum
        .originalimage
        .and_then(|i| i.source)
        .or_else(|| sum.thumbnail.and_then(|i| i.source));
    Some((
        extract.trim().to_string(),
        img,
        format!("Wikipedia ({})", lang.to_uppercase()),
    ))
}

fn fetch_wiki_summary_by_lang(lang: &str, title: &str) -> Option<(String, Option<String>, String)> {
    if let Some(hit) = fetch_wiki_summary_direct(lang, title) {
        return Some(hit);
    }

    // Fallback vía búsqueda MediaWiki para resolver nombres alternativos.
    let search_url = format!(
        "https://{lang}.wikipedia.org/w/api.php?action=query&list=search&srsearch={}&format=json&srlimit=1",
        url_encode(title)
    );
    let sr: WikiSearchResp = get_json(&search_url).ok()?;
    let hit = sr.query?.search?.into_iter().next()?;
    fetch_wiki_summary_direct(lang, &hit.title)
}

/// Obtiene fotos de alta resolución (Deezer + Wikimedia) y biografía/contexto (Wikipedia ES → EN).
pub fn fetch_rich_media_info(artist: &str, album: &str) -> RichMediaInfo {
    let clean_artist = clean_name(artist);
    let clean_album = clean_name(album);

    let mut info = RichMediaInfo {
        artist_name: clean_artist.clone(),
        album_title: clean_album.clone(),
        ..Default::default()
    };

    if clean_artist.is_empty() || clean_artist.eq_ignore_ascii_case("artista") {
        return info;
    }

    let mut artist_img = fetch_deezer_artist_image(&clean_artist);

    if let Some((bio, wiki_img, src)) = fetch_wiki_summary_by_lang("es", &clean_artist)
        .or_else(|| fetch_wiki_summary_by_lang("en", &clean_artist))
    {
        info.artist_bio = Some(bio);
        info.artist_source = Some(src);
        if artist_img.is_none() {
            artist_img = wiki_img;
        }
    }
    info.artist_image_url = artist_img;

    if !clean_album.is_empty()
        && !clean_album.eq_ignore_ascii_case("mp3")
        && !clean_album.eq_ignore_ascii_case("álbum desconocido")
    {
        let mut alb_cover = fetch_deezer_album_cover(&clean_artist, &clean_album);
        let q_es = format!("{clean_album} {clean_artist} álbum");
        let q_en = format!("{clean_album} {clean_artist} album");
        let is_distinct = |(s, _, _): &(String, Option<String>, String)| {
            info.artist_bio.as_deref() != Some(s.as_str())
        };
        if let Some((summary, wiki_img, src)) =
            fetch_wiki_summary_direct("es", &format!("{clean_album} (álbum)"))
                .filter(is_distinct)
                .or_else(|| {
                    fetch_wiki_summary_direct("es", &format!("{clean_album} (album)"))
                        .filter(is_distinct)
                })
                .or_else(|| {
                    fetch_wiki_summary_direct("en", &format!("{clean_album} (album)"))
                        .filter(is_distinct)
                })
                .or_else(|| fetch_wiki_summary_by_lang("es", &q_es).filter(is_distinct))
                .or_else(|| fetch_wiki_summary_by_lang("en", &q_en).filter(is_distinct))
        {
            info.album_summary = Some(summary);
            info.album_source = Some(src);
            if alb_cover.is_none() {
                alb_cover = wiki_img;
            }
        }
        info.album_cover_url = alb_cover;
    }

    info
}
