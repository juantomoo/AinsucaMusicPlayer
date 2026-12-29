use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::http::{Result, decode_html_entities, get_json, is_http_url, url_encode};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamingSource {
    MusicMp3,
    Audius,
    HearThis,
    Archive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudiusGenre {
    All,
    Electronic,
    Rock,
    Ambient,
    Alternative,
    Jazz,
    HipHop,
    Latin,
}

impl AudiusGenre {
    pub fn as_param(self) -> Option<&'static str> {
        match self {
            AudiusGenre::All => None,
            AudiusGenre::Electronic => Some("Electronic"),
            AudiusGenre::Rock => Some("Rock"),
            AudiusGenre::Ambient => Some("Ambient"),
            AudiusGenre::Alternative => Some("Alternative"),
            AudiusGenre::Jazz => Some("Jazz"),
            AudiusGenre::HipHop => Some("Hip-Hop/Rap"),
            AudiusGenre::Latin => Some("Latin"),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            AudiusGenre::All => "Tendencias",
            AudiusGenre::Electronic => "Electrónica",
            AudiusGenre::Rock => "Rock",
            AudiusGenre::Ambient => "Ambient",
            AudiusGenre::Alternative => "Alternativo",
            AudiusGenre::Jazz => "Jazz",
            AudiusGenre::HipHop => "Hip-Hop",
            AudiusGenre::Latin => "Latino",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveCategory {
    Netlabels,
    Concerts,
    Spanish,
}

impl ArchiveCategory {
    pub fn label(self) -> &'static str {
        match self {
            ArchiveCategory::Netlabels => "Netlabels & Álbumes",
            ArchiveCategory::Concerts => "Conciertos (etree)",
            ArchiveCategory::Spanish => "En español",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StreamingKind {
    Track,
    Album,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StreamingItem {
    pub id: String,
    pub source: String,
    pub kind: StreamingKind,
    pub title: String,
    pub artist: String,
    pub meta: String,
    pub duration_ms: Option<u64>,
    pub artwork_url: Option<String>,
    pub stream_url: Option<String>,
    pub referer: Option<String>,
    pub user_agent: Option<String>,
}

#[derive(Debug, Deserialize)]
struct AudiusEnvelope {
    data: Option<Vec<AudiusTrack>>,
}

#[derive(Debug, Deserialize)]
struct AudiusTrack {
    id: String,
    title: Option<String>,
    genre: Option<String>,
    duration: Option<u64>,
    play_count: Option<u64>,
    user: Option<AudiusUser>,
    artwork: Option<Value>,
}

#[derive(Debug, Deserialize)]
struct AudiusUser {
    name: Option<String>,
    handle: Option<String>,
}

pub fn fetch_audius_tracks(
    genre: AudiusGenre,
    query: Option<&str>,
    limit: usize,
) -> Result<Vec<StreamingItem>> {
    let url = if let Some(q) = query.map(str::trim).filter(|s| !s.is_empty()) {
        format!(
            "https://api.audius.co/v1/tracks/search?query={}&app_name=Ainsuca&limit={limit}",
            url_encode(q)
        )
    } else if let Some(g) = genre.as_param() {
        format!(
            "https://api.audius.co/v1/tracks/trending?genre={}&app_name=Ainsuca&limit={limit}",
            url_encode(g)
        )
    } else {
        format!("https://api.audius.co/v1/tracks/trending?app_name=Ainsuca&limit={limit}")
    };

    let env: AudiusEnvelope = get_json(&url)?;
    let items = env
        .data
        .unwrap_or_default()
        .into_iter()
        .map(|t| {
            let artist = t
                .user
                .and_then(|u| u.name.or(u.handle))
                .unwrap_or_else(|| "Artista Audius".into());
            let art = t.artwork.and_then(|v| {
                v.get("480x480")
                    .or_else(|| v.get("150x150"))
                    .and_then(Value::as_str)
                    .map(ToString::to_string)
            });
            let meta = [
                t.genre.filter(|g| !g.is_empty()),
                t.play_count.map(|c| format!("{c} repr.")),
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" · ");
            StreamingItem {
                id: format!("audius:{}", t.id),
                source: "Audius".into(),
                kind: StreamingKind::Track,
                title: t.title.unwrap_or_else(|| "Sin título".into()),
                artist,
                meta,
                duration_ms: t.duration.map(|s| s * 1000),
                artwork_url: art,
                stream_url: Some(format!(
                    "https://api.audius.co/v1/tracks/{}/stream?app_name=Ainsuca",
                    url_encode(&t.id)
                )),
                referer: None,
                user_agent: None,
            }
        })
        .collect();
    Ok(items)
}

#[derive(Debug, Deserialize)]
struct HearThisTrack {
    id: Option<Value>,
    title: Option<String>,
    genre: Option<String>,
    duration: Option<Value>,
    artwork_url: Option<String>,
    thumb: Option<String>,
    stream_url: Option<String>,
    user: Option<HearThisUser>,
}

#[derive(Debug, Deserialize)]
struct HearThisUser {
    username: Option<String>,
}

fn value_as_u64(v: Option<&Value>) -> Option<u64> {
    match v {
        Some(Value::Number(n)) => n.as_u64(),
        Some(Value::String(s)) => s.parse::<u64>().ok(),
        _ => None,
    }
}

pub fn fetch_hearthis_tracks(query: Option<&str>, limit: usize) -> Result<Vec<StreamingItem>> {
    let url = if let Some(q) = query.map(str::trim).filter(|s| !s.is_empty()) {
        format!(
            "https://api-v2.hearthis.at/search/?t={}&page=1&count={limit}",
            url_encode(q)
        )
    } else {
        format!("https://api-v2.hearthis.at/feed/?type=popular&page=1&count={limit}")
    };

    let list: Vec<HearThisTrack> = get_json(&url)?;
    let items = list
        .into_iter()
        .filter_map(|t| {
            let stream_url = t.stream_url.filter(|u| is_http_url(u))?;
            let id_str = t
                .id
                .map(|v| match v {
                    Value::String(s) => s,
                    Value::Number(n) => n.to_string(),
                    _ => String::new(),
                })
                .unwrap_or_else(|| stream_url.clone());
            let dur_ms = value_as_u64(t.duration.as_ref()).map(|s| s * 1000);
            let artist = t
                .user
                .and_then(|u| u.username)
                .unwrap_or_else(|| "HearThis".into());
            let art = t.artwork_url.or(t.thumb).filter(|u| is_http_url(u));
            Some(StreamingItem {
                id: format!("hearthis:{id_str}"),
                source: "HearThis".into(),
                kind: StreamingKind::Track,
                title: decode_html_entities(&t.title.unwrap_or_else(|| "Mix".into())),
                artist: decode_html_entities(&artist),
                meta: t.genre.unwrap_or_else(|| "Set / Mix".into()),
                duration_ms: dur_ms,
                artwork_url: art,
                stream_url: Some(stream_url),
                referer: Some("https://hearthis.at/".into()),
                user_agent: None,
            })
        })
        .collect();
    Ok(items)
}

#[derive(Debug, Deserialize)]
struct ArchiveSearchResp {
    response: Option<ArchiveDocsWrap>,
}

#[derive(Debug, Deserialize)]
struct ArchiveDocsWrap {
    docs: Option<Vec<ArchiveDoc>>,
}

#[derive(Debug, Deserialize)]
struct ArchiveDoc {
    identifier: String,
    title: Option<Value>,
    creator: Option<Value>,
    year: Option<Value>,
}

fn value_first_str(v: Option<&Value>) -> Option<String> {
    match v {
        Some(Value::String(s)) => Some(s.clone()),
        Some(Value::Number(n)) => Some(n.to_string()),
        Some(Value::Array(arr)) => arr.first().and_then(Value::as_str).map(ToString::to_string),
        _ => None,
    }
}

pub fn fetch_archive_albums(
    cat: ArchiveCategory,
    query: Option<&str>,
    limit: usize,
) -> Result<Vec<StreamingItem>> {
    let q = if let Some(search) = query.map(str::trim).filter(|s| !s.is_empty()) {
        let escaped: String = search
            .chars()
            .filter(|c| !matches!(c, '"' | '(' | ')' | '[' | ']' | '{' | '}' | '\\' | '*' | '?'))
            .collect();
        let escaped = escaped.trim();
        format!(
            "(title:({escaped}) OR creator:({escaped}) OR subject:({escaped})) AND (mediatype:audio OR mediatype:etree) AND format:\"VBR MP3\""
        )
    } else {
        match cat {
            ArchiveCategory::Concerts => "collection:etree AND format:\"VBR MP3\"".into(),
            ArchiveCategory::Spanish => {
                "(language:spa OR language:Spanish OR subject:(tango OR bolero OR salsa OR cumbia OR rock en espanol)) AND (mediatype:audio OR mediatype:etree) AND format:\"VBR MP3\"".into()
            }
            ArchiveCategory::Netlabels => {
                "(collection:netlabels OR collection:audio_music) AND format:\"VBR MP3\"".into()
            }
        }
    };

    let url = format!(
        "https://archive.org/advancedsearch.php?q={}&fl[]=identifier,title,creator,year&sort[]=downloads+desc&rows={limit}&page=1&output=json",
        url_encode(&q)
    );
    let resp: ArchiveSearchResp = get_json(&url)?;
    let docs = resp.response.and_then(|r| r.docs).unwrap_or_default();
    let items = docs
        .into_iter()
        .map(|d| {
            let title = decode_html_entities(
                &value_first_str(d.title.as_ref()).unwrap_or_else(|| d.identifier.clone()),
            );
            let artist = decode_html_entities(
                &value_first_str(d.creator.as_ref()).unwrap_or_else(|| "Internet Archive".into()),
            );
            let year = value_first_str(d.year.as_ref()).unwrap_or_default();
            let meta = if year.is_empty() {
                "Álbum / Concierto MP3".into()
            } else {
                format!("{year} · Archive.org")
            };
            StreamingItem {
                id: d.identifier.clone(),
                source: "Archive.org".into(),
                kind: StreamingKind::Album,
                title,
                artist,
                meta,
                duration_ms: None,
                artwork_url: Some(format!(
                    "https://archive.org/services/img/{}",
                    url_encode(&d.identifier)
                )),
                stream_url: None,
                referer: Some("https://archive.org/".into()),
                user_agent: None,
            }
        })
        .collect();
    Ok(items)
}

#[derive(Debug, Deserialize)]
struct ArchiveFilesResp {
    result: Option<Vec<ArchiveFile>>,
}

#[derive(Debug, Deserialize)]
struct ArchiveFile {
    name: Option<String>,
    title: Option<String>,
    artist: Option<String>,
    creator: Option<String>,
    length: Option<String>,
}

pub fn fetch_archive_tracks(identifier: &str) -> Result<Vec<StreamingItem>> {
    let url = format!(
        "https://archive.org/metadata/{}/files",
        url_encode(identifier)
    );
    let resp: ArchiveFilesResp = get_json(&url)?;
    let artwork = format!(
        "https://archive.org/services/img/{}",
        url_encode(identifier)
    );
    let tracks = resp
        .result
        .unwrap_or_default()
        .into_iter()
        .filter_map(|f| {
            let name = f.name?;
            let lower = name.to_ascii_lowercase();
            let supported_ext = [".mp3", ".flac", ".ogg", ".opus", ".m4a"]
                .iter()
                .find(|ext| lower.ends_with(**ext))
                .copied()?;
            if name.split('/').any(|seg| seg == "..") {
                return None;
            }
            let encoded_name = name
                .split('/')
                .map(url_encode)
                .collect::<Vec<_>>()
                .join("/");
            let stream_url = format!(
                "https://archive.org/download/{}/{}",
                url_encode(identifier),
                encoded_name
            );
            let file_only = name.rsplit('/').next().unwrap_or(&name);
            let stem_len = file_only.len().saturating_sub(supported_ext.len());
            let fallback_title = file_only[..stem_len].replace('_', " ");
            let title = decode_html_entities(&f.title.unwrap_or(fallback_title));
            let artist = decode_html_entities(
                &f.artist
                    .or(f.creator)
                    .unwrap_or_else(|| identifier.to_string()),
            );
            let dur_ms = f
                .length
                .as_deref()
                .and_then(parse_archive_length_secs)
                .map(|s| s * 1000);
            Some(StreamingItem {
                id: format!("arch:{identifier}:{name}"),
                source: "Archive.org".into(),
                kind: StreamingKind::Track,
                title,
                artist,
                meta: identifier.to_string(),
                duration_ms: dur_ms,
                artwork_url: Some(artwork.clone()),
                stream_url: Some(stream_url),
                referer: Some("https://archive.org/".into()),
                user_agent: None,
            })
        })
        .take(80)
        .collect();
    Ok(tracks)
}

fn parse_archive_length_secs(raw: &str) -> Option<u64> {
    let trimmed = raw.trim();
    if let Ok(secs) = trimmed.parse::<f64>() {
        return Some(secs.max(0.0) as u64);
    }
    let parts: Vec<&str> = trimmed.split(':').collect();
    match parts.len() {
        2 => {
            let m = parts[0].parse::<u64>().ok()?;
            let s = parts[1].parse::<u64>().ok()?;
            Some(m * 60 + s)
        }
        3 => {
            let h = parts[0].parse::<u64>().ok()?;
            let m = parts[1].parse::<u64>().ok()?;
            let s = parts[2].parse::<u64>().ok()?;
            Some(h * 3600 + m * 60 + s)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_archive_durations() {
        assert_eq!(parse_archive_length_secs("245.6"), Some(245));
        assert_eq!(parse_archive_length_secs("4:12"), Some(252));
        assert_eq!(parse_archive_length_secs("1:02:03"), Some(3723));
    }

    #[test]
    fn encodes_query_params_safely() {
        assert_eq!(url_encode("rock en español"), "rock%20en%20espa%C3%B1ol");
    }
}
