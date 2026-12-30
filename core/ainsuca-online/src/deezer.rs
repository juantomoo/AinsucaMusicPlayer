use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::http::{OnlineError, Result, get_json, is_http_url, url_encode};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogArtist {
    pub id: u64,
    pub name: String,
    pub image_url: Option<String>,
    pub fans: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogAlbum {
    pub id: u64,
    pub title: String,
    pub artist: String,
    pub artist_id: Option<u64>,
    pub cover_url: Option<String>,
    pub release_date: Option<String>,
    pub record_type: String,
    pub track_count: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogTrack {
    pub id: u64,
    pub title: String,
    pub artist: String,
    pub artist_id: Option<u64>,
    pub album: String,
    pub album_id: Option<u64>,
    pub duration_ms: u64,
    pub cover_url: Option<String>,
    pub preview_url: Option<String>,
    pub isrc: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogPlaylist {
    pub id: u64,
    pub title: String,
    pub creator: String,
    pub cover_url: Option<String>,
    pub track_count: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UniversalCatalog {
    pub artists: Vec<CatalogArtist>,
    pub albums: Vec<CatalogAlbum>,
    pub tracks: Vec<CatalogTrack>,
    pub playlists: Vec<CatalogPlaylist>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArtistDetail {
    pub artist: CatalogArtist,
    pub top_tracks: Vec<CatalogTrack>,
    pub albums: Vec<CatalogAlbum>,
    pub related: Vec<CatalogArtist>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlaylistDetail {
    pub playlist: CatalogPlaylist,
    pub description: Option<String>,
    pub tracks: Vec<CatalogTrack>,
}

fn pick_img(v: &Value, keys: &[&str]) -> Option<String> {
    for k in keys {
        if let Some(s) = v.get(*k).and_then(|x| x.as_str())
            && is_http_url(s)
        {
            return Some(s.to_string());
        }
    }
    None
}

fn parse_artist(v: &Value) -> Option<CatalogArtist> {
    let id = v.get("id")?.as_u64()?;
    let name = v.get("name")?.as_str()?.trim().to_string();
    if name.is_empty() {
        return None;
    }
    Some(CatalogArtist {
        id,
        name,
        image_url: pick_img(v, &["picture_xl", "picture_big", "picture_medium"]),
        fans: v.get("nb_fan").and_then(|x| x.as_u64()).unwrap_or(0),
    })
}

fn parse_album(v: &Value, fallback_artist: Option<(&str, u64)>) -> Option<CatalogAlbum> {
    let id = v.get("id")?.as_u64()?;
    let title = v.get("title")?.as_str()?.trim().to_string();
    let artist = v
        .get("artist")
        .and_then(|a| a.get("name"))
        .and_then(|x| x.as_str())
        .or_else(|| fallback_artist.map(|(n, _)| n))
        .unwrap_or("Artista")
        .to_string();
    let artist_id = v
        .get("artist")
        .and_then(|a| a.get("id"))
        .and_then(|x| x.as_u64())
        .or_else(|| fallback_artist.map(|(_, i)| i));
    Some(CatalogAlbum {
        id,
        title,
        artist,
        artist_id,
        cover_url: pick_img(v, &["cover_xl", "cover_big", "cover_medium"]),
        release_date: v
            .get("release_date")
            .and_then(|x| x.as_str())
            .filter(|s| !s.is_empty())
            .map(ToString::to_string),
        record_type: v
            .get("record_type")
            .and_then(|x| x.as_str())
            .unwrap_or("album")
            .to_string(),
        track_count: v.get("nb_tracks").and_then(|x| x.as_u64()).unwrap_or(0),
    })
}

fn parse_track(v: &Value, fallback_album: Option<(&str, u64, Option<&str>)>) -> Option<CatalogTrack> {
    let id = v.get("id")?.as_u64()?;
    let title = v.get("title")?.as_str()?.trim().to_string();
    let artist = v
        .get("artist")
        .and_then(|a| a.get("name"))
        .and_then(|x| x.as_str())
        .unwrap_or("Artista")
        .to_string();
    let artist_id = v.get("artist").and_then(|a| a.get("id")).and_then(|x| x.as_u64());
    let album = v
        .get("album")
        .and_then(|a| a.get("title"))
        .and_then(|x| x.as_str())
        .or_else(|| fallback_album.map(|(n, _, _)| n))
        .unwrap_or("")
        .to_string();
    let album_id = v
        .get("album")
        .and_then(|a| a.get("id"))
        .and_then(|x| x.as_u64())
        .or_else(|| fallback_album.map(|(_, i, _)| i));
    let cover_url = v
        .get("album")
        .and_then(|a| pick_img(a, &["cover_xl", "cover_big", "cover_medium"]))
        .or_else(|| fallback_album.and_then(|(_, _, c)| c.map(ToString::to_string)));
    Some(CatalogTrack {
        id,
        title,
        artist,
        artist_id,
        album,
        album_id,
        duration_ms: v.get("duration").and_then(|x| x.as_u64()).unwrap_or(0) * 1000,
        cover_url,
        preview_url: v
            .get("preview")
            .and_then(|x| x.as_str())
            .filter(|u| is_http_url(u))
            .map(ToString::to_string),
        isrc: v
            .get("isrc")
            .and_then(|x| x.as_str())
            .filter(|s| !s.is_empty())
            .map(ToString::to_string),
    })
}

fn parse_playlist(v: &Value) -> Option<CatalogPlaylist> {
    let id = v.get("id")?.as_u64()?;
    let title = v.get("title")?.as_str()?.trim().to_string();
    let creator = v
        .get("user")
        .or_else(|| v.get("creator"))
        .and_then(|u| u.get("name"))
        .and_then(|x| x.as_str())
        .unwrap_or("Catálogo global")
        .to_string();
    Some(CatalogPlaylist {
        id,
        title,
        creator,
        cover_url: pick_img(v, &["picture_xl", "picture_big", "picture_medium"]),
        track_count: v.get("nb_tracks").and_then(|x| x.as_u64()).unwrap_or(0),
    })
}

pub fn parse_deezer_playlist_id(raw: &str) -> Option<u64> {
    let trimmed = raw.trim();
    if let Ok(id) = trimmed.parse::<u64>() {
        return Some(id);
    }
    if let Some(pos) = trimmed.find("/playlist/") {
        let after = &trimmed[pos + "/playlist/".len()..];
        let digits: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
        return digits.parse::<u64>().ok();
    }
    None
}

pub fn fetch_deezer_charts(limit: usize) -> Result<UniversalCatalog> {
    let url = format!("https://api.deezer.com/chart/0?limit={}", limit.clamp(1, 30));
    let v: Value = get_json(&url)?;
    let list = |key: &str| v.get(key).and_then(|x| x.get("data")).and_then(|x| x.as_array());
    Ok(UniversalCatalog {
        artists: list("artists")
            .map(|a| a.iter().filter_map(parse_artist).collect())
            .unwrap_or_default(),
        albums: list("albums")
            .map(|a| a.iter().filter_map(|x| parse_album(x, None)).collect())
            .unwrap_or_default(),
        tracks: list("tracks")
            .map(|a| a.iter().filter_map(|x| parse_track(x, None)).collect())
            .unwrap_or_default(),
        playlists: list("playlists")
            .map(|a| a.iter().filter_map(parse_playlist).collect())
            .unwrap_or_default(),
    })
}

pub fn search_deezer_universal(query: &str, limit: usize) -> Result<UniversalCatalog> {
    let q = query.trim();
    if q.is_empty() {
        return fetch_deezer_charts(limit);
    }
    let lim = limit.clamp(1, 25);
    let enc = url_encode(q);
    let tracks_v: Value = get_json(&format!("https://api.deezer.com/search/track?q={enc}&limit={lim}"))?;
    let artists_v: Value = get_json(&format!("https://api.deezer.com/search/artist?q={enc}&limit={}", lim.min(12))).unwrap_or(Value::Null);
    let albums_v: Value = get_json(&format!("https://api.deezer.com/search/album?q={enc}&limit={}", lim.min(12))).unwrap_or(Value::Null);
    let pls_v: Value = get_json(&format!("https://api.deezer.com/search/playlist?q={enc}&limit={}", lim.min(12))).unwrap_or(Value::Null);

    Ok(UniversalCatalog {
        tracks: tracks_v
            .get("data")
            .and_then(|x| x.as_array())
            .map(|a| a.iter().filter_map(|x| parse_track(x, None)).collect())
            .unwrap_or_default(),
        artists: artists_v
            .get("data")
            .and_then(|x| x.as_array())
            .map(|a| a.iter().filter_map(parse_artist).collect())
            .unwrap_or_default(),
        albums: albums_v
            .get("data")
            .and_then(|x| x.as_array())
            .map(|a| a.iter().filter_map(|x| parse_album(x, None)).collect())
            .unwrap_or_default(),
        playlists: pls_v
            .get("data")
            .and_then(|x| x.as_array())
            .map(|a| a.iter().filter_map(parse_playlist).collect())
            .unwrap_or_default(),
    })
}

pub fn fetch_deezer_artist_detail(artist_id: u64) -> Result<ArtistDetail> {
    let a_val: Value = get_json(&format!("https://api.deezer.com/artist/{artist_id}"))?;
    let artist = parse_artist(&a_val)
        .ok_or_else(|| OnlineError::Empty)?;
    let top_v: Value = get_json(&format!("https://api.deezer.com/artist/{artist_id}/top?limit=25")).unwrap_or(Value::Null);
    let alb_v: Value = get_json(&format!("https://api.deezer.com/artist/{artist_id}/albums?limit=40")).unwrap_or(Value::Null);
    let rel_v: Value = get_json(&format!("https://api.deezer.com/artist/{artist_id}/related?limit=16")).unwrap_or(Value::Null);

    Ok(ArtistDetail {
        top_tracks: top_v
            .get("data")
            .and_then(|x| x.as_array())
            .map(|a| a.iter().filter_map(|x| parse_track(x, None)).collect())
            .unwrap_or_default(),
        albums: alb_v
            .get("data")
            .and_then(|x| x.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| parse_album(x, Some((&artist.name, artist.id))))
                    .collect()
            })
            .unwrap_or_default(),
        related: rel_v
            .get("data")
            .and_then(|x| x.as_array())
            .map(|a| a.iter().filter_map(parse_artist).collect())
            .unwrap_or_default(),
        artist,
    })
}

pub fn fetch_deezer_album_tracks(album_id: u64) -> Result<(CatalogAlbum, Vec<CatalogTrack>)> {
    let v: Value = get_json(&format!("https://api.deezer.com/album/{album_id}"))?;
    let album = parse_album(&v, None).ok_or(OnlineError::Empty)?;
    let cover_ref = album.cover_url.as_deref();
    let tracks = v
        .get("tracks")
        .and_then(|t| t.get("data"))
        .and_then(|a| a.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|x| parse_track(x, Some((&album.title, album.id, cover_ref))))
                .collect()
        })
        .unwrap_or_default();
    Ok((album, tracks))
}

pub fn fetch_deezer_playlist(playlist_id: u64) -> Result<PlaylistDetail> {
    let v: Value = get_json(&format!("https://api.deezer.com/playlist/{playlist_id}"))?;
    let playlist = parse_playlist(&v).ok_or(OnlineError::Empty)?;
    let description = v
        .get("description")
        .and_then(|x| x.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(ToString::to_string);
    let tracks = v
        .get("tracks")
        .and_then(|t| t.get("data"))
        .and_then(|a| a.as_array())
        .map(|arr| arr.iter().filter_map(|x| parse_track(x, None)).collect())
        .unwrap_or_default();
    Ok(PlaylistDetail {
        playlist,
        description,
        tracks,
    })
}

pub fn norm_catalog_key(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Construye un catálogo personalizado en Deezer a partir de los artistas semilla
/// derivados de la biblioteca local y los niveles de preferencia (`taste_profile`).
/// Si `seed_artists` está vacío, devuelve únicamente los charts globales sin personalizar.
pub fn fetch_deezer_personalized(
    seed_artists: &[String],
    disliked_artist_keys: &[String],
    disliked_track_keys: &[String],
    limit: usize,
) -> Result<(UniversalCatalog, Vec<String>)> {
    let clean_seeds: Vec<String> = seed_artists
        .iter()
        .map(|s| s.trim().to_string())
        .filter(|s| {
            let k = norm_catalog_key(s);
            !k.is_empty()
                && k != "various artists"
                && k != "artista desconocido"
                && k != "desconocido"
                && !disliked_artist_keys.iter().any(|d| d == &k)
        })
        .take(4)
        .collect();

    if clean_seeds.is_empty() {
        return Ok((fetch_deezer_charts(limit)?, Vec::new()));
    }

    let mut artists = Vec::new();
    let mut albums = Vec::new();
    let mut tracks = Vec::new();
    let mut playlists = Vec::new();
    let mut used_seeds = Vec::new();

    let mut seen_art = std::collections::HashSet::new();
    let mut seen_alb = std::collections::HashSet::new();
    let mut seen_tr = std::collections::HashSet::new();
    let mut seen_pl = std::collections::HashSet::new();

    let is_disliked = |artist: &str, title: &str| -> bool {
        let ak = norm_catalog_key(artist);
        let tk = norm_catalog_key(title);
        disliked_track_keys.iter().any(|d| d == &format!("{ak}::{tk}"))
    };

    struct SeedBatch {
        seed_name: String,
        artists: Vec<CatalogArtist>,
        albums: Vec<CatalogAlbum>,
        tracks: Vec<CatalogTrack>,
        playlists: Vec<CatalogPlaylist>,
    }

    let (seed_batches, charts_res) = std::thread::scope(|s| {
        let charts_handle = s.spawn(move || fetch_deezer_charts(limit));
        let seed_handles: Vec<_> = clean_seeds
            .iter()
            .map(|seed| {
                s.spawn(move || -> Option<SeedBatch> {
                    let enc = url_encode(seed);
                    let s_val: Value =
                        get_json(&format!("https://api.deezer.com/search/artist?q={enc}&limit=1"))
                            .unwrap_or(Value::Null);
                    let first = s_val
                        .get("data")
                        .and_then(|d| d.as_array())
                        .and_then(|a| a.first())?;
                    let artist_obj = parse_artist(first)?;
                    let aid = artist_obj.id;

                    let (rel_v, alb_v, top_v, pl_v) = std::thread::scope(|inner| {
                        let h_rel = inner.spawn(|| {
                            get_json(&format!("https://api.deezer.com/artist/{aid}/related?limit=6"))
                                .unwrap_or(Value::Null)
                        });
                        let h_alb = inner.spawn(|| {
                            get_json(&format!("https://api.deezer.com/artist/{aid}/albums?limit=6"))
                                .unwrap_or(Value::Null)
                        });
                        let h_top = inner.spawn(|| {
                            get_json(&format!("https://api.deezer.com/artist/{aid}/top?limit=6"))
                                .unwrap_or(Value::Null)
                        });
                        let h_pl = inner.spawn(|| {
                            get_json(&format!(
                                "https://api.deezer.com/search/playlist?q={enc}&limit=3"
                            ))
                            .unwrap_or(Value::Null)
                        });
                        (
                            h_rel.join().unwrap_or(Value::Null),
                            h_alb.join().unwrap_or(Value::Null),
                            h_top.join().unwrap_or(Value::Null),
                            h_pl.join().unwrap_or(Value::Null),
                        )
                    });

                    let mut b_artists = Vec::new();
                    if let Some(arr) = rel_v.get("data").and_then(|x| x.as_array()) {
                        b_artists.extend(arr.iter().filter_map(parse_artist));
                    }
                    b_artists.push(artist_obj.clone());

                    let mut b_albums = Vec::new();
                    if let Some(arr) = alb_v.get("data").and_then(|x| x.as_array()) {
                        b_albums.extend(
                            arr.iter()
                                .filter_map(|x| parse_album(x, Some((&artist_obj.name, aid)))),
                        );
                    }

                    let mut b_tracks = Vec::new();
                    if let Some(arr) = top_v.get("data").and_then(|x| x.as_array()) {
                        b_tracks.extend(arr.iter().filter_map(|x| parse_track(x, None)));
                    }

                    let mut b_playlists = Vec::new();
                    if let Some(arr) = pl_v.get("data").and_then(|x| x.as_array()) {
                        b_playlists.extend(arr.iter().filter_map(parse_playlist));
                    }

                    Some(SeedBatch {
                        seed_name: artist_obj.name,
                        artists: b_artists,
                        albums: b_albums,
                        tracks: b_tracks,
                        playlists: b_playlists,
                    })
                })
            })
            .collect();

        let batches: Vec<SeedBatch> = seed_handles
            .into_iter()
            .filter_map(|h| h.join().ok().flatten())
            .collect();
        let charts = charts_handle.join().ok().and_then(|r| r.ok());
        (batches, charts)
    });

    for batch in seed_batches {
        used_seeds.push(batch.seed_name);
        for r in batch.artists {
            if !disliked_artist_keys.iter().any(|d| d == &norm_catalog_key(&r.name))
                && seen_art.insert(r.id)
            {
                artists.push(r);
            }
        }
        for al in batch.albums {
            if seen_alb.insert(al.id) {
                albums.push(al);
            }
        }
        for tr in batch.tracks {
            if !is_disliked(&tr.artist, &tr.title) && seen_tr.insert(tr.id) {
                tracks.push(tr);
            }
        }
        for pl in batch.playlists {
            if seen_pl.insert(pl.id) {
                playlists.push(pl);
            }
        }
    }

    // Ordenar álbumes por fecha más reciente primero
    albums.sort_by(|a, b| b.release_date.cmp(&a.release_date));

    // Completar con charts globales para descubrimiento equilibrado
    if let Some(charts) = charts_res {
        for a in charts.artists {
            if !disliked_artist_keys.iter().any(|d| d == &norm_catalog_key(&a.name))
                && seen_art.insert(a.id)
            {
                artists.push(a);
            }
        }
        for al in charts.albums {
            if seen_alb.insert(al.id) {
                albums.push(al);
            }
        }
        for tr in charts.tracks {
            if !is_disliked(&tr.artist, &tr.title) && seen_tr.insert(tr.id) {
                tracks.push(tr);
            }
        }
        for pl in charts.playlists {
            if seen_pl.insert(pl.id) {
                playlists.push(pl);
            }
        }
    }

    artists.truncate(limit.max(12));
    albums.truncate(limit.max(12));
    tracks.truncate(limit.max(18));
    playlists.truncate(limit.max(12));

    Ok((
        UniversalCatalog {
            artists,
            albums,
            tracks,
            playlists,
        },
        used_seeds,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_deezer_playlist_ids_from_urls_and_numbers() {
        assert_eq!(
            parse_deezer_playlist_id("https://www.deezer.com/es/playlist/908622995?utm_source=x"),
            Some(908622995)
        );
        assert_eq!(parse_deezer_playlist_id("123456"), Some(123456));
        assert_eq!(parse_deezer_playlist_id("https://open.spotify.com/playlist/abc"), None);
    }

    #[test]
    fn norm_catalog_key_strips_punctuation() {
        assert_eq!(norm_catalog_key("Depeche Mode — Live!"), "depeche mode live");
    }
}
