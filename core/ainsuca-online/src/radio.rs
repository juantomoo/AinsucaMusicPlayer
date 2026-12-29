use serde::{Deserialize, Serialize};

use crate::http::{OnlineError, Result, get_json, is_http_url, url_encode};

const RADIO_BROWSER_MIRRORS: &[&str] = &[
    "https://de1.api.radio-browser.info",
    "https://at1.api.radio-browser.info",
    "https://fi1.api.radio-browser.info",
    "https://all.api.radio-browser.info",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RadioCategory {
    Colombia,
    TopWorld,
    SomaFm,
    Rock,
    Electronic,
    Jazz,
    Salsa,
    Ambient,
    Classical,
}

pub const RADIO_CATEGORIES: &[(RadioCategory, &str)] = &[
    (RadioCategory::Colombia, "Colombia"),
    (RadioCategory::SomaFm, "SomaFM"),
    (RadioCategory::TopWorld, "Top Mundial"),
    (RadioCategory::Rock, "Rock"),
    (RadioCategory::Electronic, "Electrónica"),
    (RadioCategory::Jazz, "Jazz"),
    (RadioCategory::Salsa, "Salsa"),
    (RadioCategory::Ambient, "Ambient"),
    (RadioCategory::Classical, "Clásica"),
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RadioStation {
    pub id: String,
    pub source: String,
    pub name: String,
    pub stream_url: String,
    pub country: String,
    pub tags: String,
    pub codec: String,
    pub bitrate_kbps: u32,
    pub artwork_url: Option<String>,
    pub votes: u64,
}

#[derive(Debug, Deserialize)]
struct RbStation {
    stationuuid: Option<String>,
    name: Option<String>,
    url_resolved: Option<String>,
    url: Option<String>,
    countrycode: Option<String>,
    country: Option<String>,
    tags: Option<String>,
    codec: Option<String>,
    bitrate: Option<u32>,
    favicon: Option<String>,
    votes: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct SomaChannel {
    id: String,
    title: String,
    description: Option<String>,
    genre: Option<String>,
    image: Option<String>,
    xlimage: Option<String>,
    listeners: Option<String>,
}

#[derive(Debug, Deserialize)]
struct SomaResponse {
    channels: Vec<SomaChannel>,
}

pub fn fetch_somafm_channels(query: Option<&str>) -> Result<Vec<RadioStation>> {
    let resp: SomaResponse = get_json("https://somafm.com/channels.json")?;
    let filter = query
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty());

    let mut stations: Vec<RadioStation> = resp
        .channels
        .into_iter()
        .filter_map(|c| {
            let genre = c.genre.unwrap_or_default();
            let desc = c.description.unwrap_or_default();
            if let Some(ref f) = filter {
                let hay = format!("{} {} {}", c.title, genre, desc).to_lowercase();
                if !hay.contains(f) {
                    return None;
                }
            }
            let artwork = c.xlimage.or(c.image).filter(|s| is_http_url(s));
            let listeners = c.listeners.and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
            Some(RadioStation {
                id: format!("somafm:{}", c.id),
                source: "SomaFM".into(),
                name: c.title,
                stream_url: format!("https://ice1.somafm.com/{}-128-mp3", url_encode(&c.id)),
                country: "US".into(),
                tags: if genre.is_empty() {
                    desc
                } else {
                    genre
                },
                codec: "MP3".into(),
                bitrate_kbps: 128,
                artwork_url: artwork,
                votes: listeners,
            })
        })
        .collect();

    stations.sort_by(|a, b| b.votes.cmp(&a.votes));
    Ok(stations)
}

pub fn fetch_radio_browser(
    category: RadioCategory,
    query: Option<&str>,
    limit: usize,
) -> Result<Vec<RadioStation>> {
    if category == RadioCategory::SomaFm {
        return fetch_somafm_channels(query);
    }

    let clean_q = query.map(str::trim).filter(|s| !s.is_empty());
    let path = if let Some(q) = clean_q {
        format!(
            "/json/stations/search?name={}&limit={limit}&hidebroken=true&order=votes&reverse=true",
            url_encode(q)
        )
    } else {
        match category {
            RadioCategory::Colombia => {
                format!(
                    "/json/stations/bycountrycodeexact/CO?limit={limit}&hidebroken=true&order=votes&reverse=true"
                )
            }
            RadioCategory::TopWorld => format!("/json/stations/topvote/{limit}"),
            RadioCategory::Rock => tag_path("rock", limit),
            RadioCategory::Electronic => tag_path("electronic", limit),
            RadioCategory::Jazz => tag_path("jazz", limit),
            RadioCategory::Salsa => tag_path("salsa", limit),
            RadioCategory::Ambient => tag_path("ambient", limit),
            RadioCategory::Classical => tag_path("classical", limit),
            RadioCategory::SomaFm => unreachable!(),
        }
    };

    let mut errors: Vec<String> = Vec::new();
    for mirror in RADIO_BROWSER_MIRRORS {
        let url = format!("{mirror}{path}");
        match get_json::<Vec<RbStation>>(&url) {
            Ok(list) => {
                let stations = list
                    .into_iter()
                    .filter_map(|s| {
                        let stream = s
                            .url_resolved
                            .filter(|u| !u.trim().is_empty())
                            .or_else(|| s.url.filter(|u| !u.trim().is_empty()))?;
                        if !stream.starts_with("http://") && !stream.starts_with("https://") {
                            return None;
                        }
                        let raw_name = s.name.unwrap_or_default().trim().to_string();
                        if raw_name.is_empty() {
                            return None;
                        }
                        let favicon = s
                            .favicon
                            .filter(|f| f.starts_with("https://") || f.starts_with("http://"));
                        Some(RadioStation {
                            id: s
                                .stationuuid
                                .map(|u| format!("rb:{u}"))
                                .unwrap_or_else(|| format!("rb:{stream}")),
                            source: "Radio Browser".into(),
                            name: raw_name,
                            stream_url: stream,
                            country: s
                                .countrycode
                                .filter(|c| !c.is_empty())
                                .or(s.country)
                                .unwrap_or_else(|| "INT".into()),
                            tags: s
                                .tags
                                .unwrap_or_default()
                                .split(',')
                                .take(4)
                                .map(str::trim)
                                .filter(|t| !t.is_empty())
                                .collect::<Vec<_>>()
                                .join(" · "),
                            codec: s
                                .codec
                                .filter(|c| !c.is_empty())
                                .unwrap_or_else(|| "STREAM".into()),
                            bitrate_kbps: s.bitrate.unwrap_or(0),
                            artwork_url: favicon,
                            votes: s.votes.unwrap_or(0),
                        })
                    })
                    .collect();
                return Ok(stations);
            }
            Err(e) => errors.push(format!("{mirror}: {e}")),
        }
    }
    Err(if errors.is_empty() {
        OnlineError::Empty
    } else {
        OnlineError::Http(errors.join(" | "))
    })
}

fn tag_path(tag: &str, limit: usize) -> String {
    format!(
        "/json/stations/bytag/{}?limit={limit}&hidebroken=true&order=votes&reverse=true",
        url_encode(tag)
    )
}
