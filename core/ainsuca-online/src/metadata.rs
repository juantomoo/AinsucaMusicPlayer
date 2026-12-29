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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SuggestedArtist {
    pub name: String,
    pub image_url: Option<String>,
    pub seed: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SuggestedAlbum {
    pub title: String,
    pub artist: String,
    pub cover_url: Option<String>,
    pub seed: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SuggestedTrack {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub cover_url: Option<String>,
    pub seed: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DiscoverySuggestions {
    pub seed_label: String,
    pub artists: Vec<SuggestedArtist>,
    pub albums: Vec<SuggestedAlbum>,
    pub tracks: Vec<SuggestedTrack>,
}

#[derive(Debug, Deserialize)]
struct DeezerArtist {
    id: Option<u64>,
    name: Option<String>,
    picture_xl: Option<String>,
    picture_big: Option<String>,
}

#[derive(Debug, Deserialize)]
struct DeezerAlbumResp {
    data: Option<Vec<DeezerAlbum>>,
}

#[derive(Debug, Deserialize)]
struct DeezerAlbum {
    title: Option<String>,
    cover_xl: Option<String>,
    cover_big: Option<String>,
    artist: Option<DeezerRefName>,
}

#[derive(Debug, Deserialize)]
struct DeezerRefName {
    name: Option<String>,
}

#[derive(Debug, Deserialize)]
struct DeezerTrackResp {
    data: Option<Vec<DeezerTrack>>,
}

#[derive(Debug, Deserialize)]
struct DeezerTrack {
    title: Option<String>,
    artist: Option<DeezerRefName>,
    album: Option<DeezerAlbumLite>,
}

#[derive(Debug, Deserialize)]
struct DeezerAlbumLite {
    title: Option<String>,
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

fn fetch_deezer_artist_id(artist: &str) -> Option<(u64, String)> {
    let url = format!(
        "https://api.deezer.com/search/artist?q={}&limit=1",
        url_encode(artist)
    );
    let resp: DeezerArtistResp = get_json(&url).ok()?;
    let a = resp.data?.into_iter().next()?;
    let id = a.id?;
    let name = a.name.unwrap_or_else(|| artist.to_string());
    Some((id, name))
}

/// Sugiere artistas, álbumes y canciones relacionados desde Deezer (sin API keys),
/// listos para abrir o reproducir en Streaming.
pub fn fetch_discovery_suggestions(seed_artists: &[String]) -> DiscoverySuggestions {
    let mut out = DiscoverySuggestions::default();
    let mut seen_artists = std::collections::HashSet::new();
    let mut seen_albums = std::collections::HashSet::new();
    let mut seen_tracks = std::collections::HashSet::new();

    for raw in seed_artists.iter().take(3) {
        let seed = clean_name(raw);
        if seed.is_empty() || seed.eq_ignore_ascii_case("artista") {
            continue;
        }
        let Some((id, resolved_name)) = fetch_deezer_artist_id(&seed) else {
            continue;
        };
        if out.seed_label.is_empty() {
            out.seed_label = resolved_name.clone();
        }
        seen_artists.insert(resolved_name.to_lowercase());

        if let Ok(rel) = get_json::<DeezerArtistResp>(&format!(
            "https://api.deezer.com/artist/{id}/related?limit=6"
        )) && let Some(items) = rel.data
        {
            for a in items {
                let Some(name) = a.name.filter(|n| !n.trim().is_empty()) else {
                    continue;
                };
                if seen_artists.insert(name.to_lowercase()) && out.artists.len() < 6 {
                    out.artists.push(SuggestedArtist {
                        name,
                        image_url: a.picture_xl.or(a.picture_big),
                        seed: resolved_name.clone(),
                    });
                }
            }
        }

        if let Ok(albs) = get_json::<DeezerAlbumResp>(&format!(
            "https://api.deezer.com/artist/{id}/albums?limit=4"
        )) && let Some(items) = albs.data
        {
            for al in items {
                let Some(title) = al.title.filter(|t| !t.trim().is_empty()) else {
                    continue;
                };
                let art = al
                    .artist
                    .and_then(|x| x.name)
                    .unwrap_or_else(|| resolved_name.clone());
                let key = format!("{}::{}", art.to_lowercase(), title.to_lowercase());
                if seen_albums.insert(key) && out.albums.len() < 6 {
                    out.albums.push(SuggestedAlbum {
                        title,
                        artist: art,
                        cover_url: al.cover_xl.or(al.cover_big),
                        seed: resolved_name.clone(),
                    });
                }
            }
        }

        if let Ok(top) = get_json::<DeezerTrackResp>(&format!(
            "https://api.deezer.com/artist/{id}/top?limit=4"
        )) && let Some(items) = top.data
        {
            for tr in items {
                let Some(title) = tr.title.filter(|t| !t.trim().is_empty()) else {
                    continue;
                };
                let art = tr
                    .artist
                    .and_then(|x| x.name)
                    .unwrap_or_else(|| resolved_name.clone());
                let alb = tr
                    .album
                    .as_ref()
                    .and_then(|x| x.title.clone())
                    .unwrap_or_default();
                let cov = tr.album.and_then(|x| x.cover_big);
                let key = format!("{}::{}", art.to_lowercase(), title.to_lowercase());
                if seen_tracks.insert(key) && out.tracks.len() < 6 {
                    out.tracks.push(SuggestedTrack {
                        title,
                        artist: art,
                        album: alb,
                        cover_url: cov,
                        seed: resolved_name.clone(),
                    });
                }
            }
        }

        if out.artists.len() >= 6 && out.albums.len() >= 6 && out.tracks.len() >= 6 {
            break;
        }
    }

    out
}
