use crate::http::{OnlineError, Result, decode_html_entities, get_text_with_referer, url_encode};
use crate::streaming::{StreamingItem, StreamingKind};

pub const MUSICMP3_REFERER: &str = "https://musicmp3.ru/";
pub const LISTEN_MP3_REFERER: &str = "https://www.goldenmp3.ru/";
pub const LISTEN_MP3_UA: &str =
    "Mozilla/5.0 (Windows NT 10.0; WOW64; rv:44.0) Gecko/20100101 Firefox/44.0";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MusicMp3Category {
    Top,
    New,
    Rock,
    PostPunk,
    Ambient,
    Electronic,
    Bolero,
    Salsa,
    Metal,
    Jazz,
    Latin,
}

impl MusicMp3Category {
    pub fn label(self) -> &'static str {
        match self {
            MusicMp3Category::Top => "Destacados",
            MusicMp3Category::New => "Nuevos",
            MusicMp3Category::Rock => "Rock",
            MusicMp3Category::PostPunk => "Post-Punk",
            MusicMp3Category::Ambient => "Ambient",
            MusicMp3Category::Electronic => "Electrónica",
            MusicMp3Category::Bolero => "Bolero",
            MusicMp3Category::Salsa => "Salsa",
            MusicMp3Category::Metal => "Metal",
            MusicMp3Category::Jazz => "Jazz",
            MusicMp3Category::Latin => "Latino",
        }
    }

    pub fn path(self) -> &'static str {
        match self {
            MusicMp3Category::Top => "/genres.html",
            MusicMp3Category::New => "/new_albums.html",
            MusicMp3Category::Rock => "/genres/rock.html",
            MusicMp3Category::PostPunk => "/genres/post-punk.html",
            MusicMp3Category::Ambient => "/genres/ambient.html",
            MusicMp3Category::Electronic => "/genres/electronic.html",
            MusicMp3Category::Bolero => "/genres/bolero.html",
            MusicMp3Category::Salsa => "/genres/salsa.html",
            MusicMp3Category::Metal => "/genres/metal.html",
            MusicMp3Category::Jazz => "/genres/jazz.html",
            MusicMp3Category::Latin => "/genres/latin.html",
        }
    }
}

pub const MUSICMP3_CATEGORIES: [MusicMp3Category; 11] = [
    MusicMp3Category::Top,
    MusicMp3Category::New,
    MusicMp3Category::Rock,
    MusicMp3Category::PostPunk,
    MusicMp3Category::Ambient,
    MusicMp3Category::Electronic,
    MusicMp3Category::Bolero,
    MusicMp3Category::Salsa,
    MusicMp3Category::Metal,
    MusicMp3Category::Jazz,
    MusicMp3Category::Latin,
];

fn extract_between<'a>(haystack: &'a str, start_pat: &str, end_pat: &str) -> Option<&'a str> {
    let idx = haystack.find(start_pat)? + start_pat.len();
    let rest = &haystack[idx..];
    let end = rest.find(end_pat)?;
    Some(&rest[..end])
}

fn upgrade_cover(raw: &str) -> String {
    let u = decode_html_entities(raw.trim());
    if u.starts_with("//") {
        format!("https:{u}")
    } else if u.starts_with('/') {
        format!("https://files.musicmp3.ru{u}")
    } else if let Some(rest) = u.strip_prefix("http://") {
        format!("https://{rest}")
    } else {
        u
    }
}

fn is_valid_rel_hex(s: &str) -> bool {
    s.len() >= 8 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn normalize_query(q: &str) -> String {
    let mut cleaned = String::with_capacity(q.len());
    let mut skip_depth = 0usize;
    for ch in q.chars() {
        match ch {
            '(' | '[' => {
                skip_depth += 1;
                cleaned.push(' ');
            }
            ')' | ']' => {
                skip_depth = skip_depth.saturating_sub(1);
                cleaned.push(' ');
            }
            '-' | '/' if skip_depth == 0 => cleaned.push(' '),
            _ if skip_depth == 0 => cleaned.push(ch),
            _ => {}
        }
    }
    cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn classify_section_label(raw_heading: &str, title: &str) -> &'static str {
    let h = raw_heading.to_ascii_lowercase();
    let t = title.to_ascii_lowercase();
    if h.contains("single") || h.contains("ep") {
        return "Sencillo / EP";
    }
    if h.contains("compil") || h.contains("best") || h.contains("collection") || h.contains("box") {
        return "Compilación";
    }
    if h.contains("live") || h.contains("concert") {
        return "En vivo";
    }
    if h.contains("remix") {
        return "Remix";
    }
    if h.contains("soundtrack") || h.contains("ost") {
        return "Banda sonora";
    }
    if t.contains("(single)") || t.ends_with(" single") || t.contains(" - single") || t.ends_with(" ep") || t.contains("(ep)") {
        return "Sencillo / EP";
    }
    if t.contains("greatest hits") || t.contains("best of") || t.contains("compilation") || t.contains("the singles") {
        return "Compilación";
    }
    if t.contains("(live") || t.contains(": live") || t.ends_with(" live") {
        return "En vivo";
    }
    if t.contains("remix") {
        return "Remix";
    }
    "Álbum"
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReleaseCategory {
    StudioAlbum,
    SingleEp,
    Compilation,
    Live,
    Remix,
    Track,
}

impl ReleaseCategory {
    pub fn section_title(self) -> &'static str {
        match self {
            ReleaseCategory::StudioAlbum => "Álbumes de estudio",
            ReleaseCategory::SingleEp => "Sencillos / EP",
            ReleaseCategory::Compilation => "Compilaciones",
            ReleaseCategory::Live => "En vivo",
            ReleaseCategory::Remix => "Remixes",
            ReleaseCategory::Track => "Canciones",
        }
    }
}

pub fn extract_item_year(item: &StreamingItem) -> Option<u16> {
    let scan = |s: &str| -> Option<u16> {
        for tok in s.split(|c: char| !c.is_ascii_digit()) {
            if tok.len() == 4
                && let Ok(y) = tok.parse::<u16>()
                && (1900..=2099).contains(&y)
            {
                return Some(y);
            }
        }
        None
    };
    scan(&item.meta).or_else(|| scan(&item.title))
}

pub fn classify_streaming_item(item: &StreamingItem) -> ReleaseCategory {
    if item.kind == StreamingKind::Track {
        return ReleaseCategory::Track;
    }
    let m = item.meta.to_ascii_lowercase();
    let t = item.title.to_ascii_lowercase();
    let id_l = item.id.to_ascii_lowercase();
    if m.contains("sencillo") || m.contains("single") || m.contains(" ep") || id_l.contains("-single.html") || id_l.contains("-ep.html") || t.ends_with(" ep") || t.contains("(ep)") || t.contains("single") {
        ReleaseCategory::SingleEp
    } else if m.contains("compilaci") || m.contains("playlist") || t.contains("greatest hits") || t.contains("best of") || t.contains("the singles") {
        ReleaseCategory::Compilation
    } else if m.contains("en vivo") || t.contains(": live") || t.contains("(live") || t.ends_with(" live") {
        ReleaseCategory::Live
    } else if m.contains("remix") || t.contains("remix") {
        ReleaseCategory::Remix
    } else {
        ReleaseCategory::StudioAlbum
    }
}

fn parse_albums_with_section(
    html: &str,
    default_artist: &str,
    section_heading: &str,
    limit: usize,
) -> Vec<StreamingItem> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();

    for blk in html.split("<div class=\"album_report\">").skip(1) {
        let Some(href) = extract_between(blk, "class=\"album_report__link\" href=\"", "\"") else {
            continue;
        };
        let Some(name) = extract_between(blk, "class=\"album_report__name\">", "<") else {
            continue;
        };
        let href = decode_html_entities(href);
        if !seen.insert(href.clone()) {
            continue;
        }
        let title = decode_html_entities(name).trim().to_string();
        let artist = extract_between(blk, "album_report__artist\"", "<")
            .and_then(|s| s.split_once('>').map(|(_, v)| v))
            .map(|s| decode_html_entities(s).trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| {
                if default_artist.is_empty() {
                    "MusicMP3".into()
                } else {
                    default_artist.into()
                }
            });
        let year = extract_between(blk, "album_report__date\">", "<")
            .map(|s| decode_html_entities(s).trim().to_string())
            .unwrap_or_default();
        let artwork = extract_between(blk, "class=\"album_report__image\" src=\"", "\"")
            .or_else(|| extract_between(blk, "<img src=\"", "\""))
            .map(upgrade_cover)
            .filter(|u| u.starts_with("http://") || u.starts_with("https://"));

        let kind_label = classify_section_label(section_heading, &title);
        let meta = if year.is_empty() {
            format!("{kind_label} · MusicMP3")
        } else {
            format!("{year} · {kind_label}")
        };

        out.push(StreamingItem {
            id: href,
            source: "MusicMP3".into(),
            kind: StreamingKind::Album,
            title,
            artist,
            meta,
            duration_ms: None,
            artwork_url: artwork,
            stream_url: None,
            referer: Some(LISTEN_MP3_REFERER.into()),
            user_agent: Some(LISTEN_MP3_UA.into()),
        });
        if out.len() >= limit {
            break;
        }
    }
    out
}

fn parse_albums(html: &str, default_artist: &str, limit: usize) -> Vec<StreamingItem> {
    parse_albums_with_section(html, default_artist, "", limit)
}

fn parse_artist_discography_html(html: &str, fallback_artist: &str, limit: usize) -> Vec<StreamingItem> {
    let artist_name = extract_between(html, "<h1 class=\"page_title__h1\"><div>", "<")
        .map(|s| decode_html_entities(s).trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| fallback_artist.to_string());

    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for sec in html.split("<div class=\"page_section\">").skip(1) {
        let heading = extract_between(sec, "class=\"page_subtitle", "</h2>")
            .and_then(|s| s.split_once('>').map(|(_, v)| v))
            .map(|s| strip_html_tags(&decode_html_entities(s)).trim().to_string())
            .unwrap_or_default();
        if heading.to_ascii_lowercase().contains("biography") {
            continue;
        }
        let items = parse_albums_with_section(sec, &artist_name, &heading, limit);
        for it in items {
            if seen.insert(it.id.clone()) {
                out.push(it);
                if out.len() >= limit {
                    return out;
                }
            }
        }
    }
    if out.is_empty() {
        return parse_albums(html, &artist_name, limit);
    }
    out
}

fn extract_artist_page_match(html: &str, query: &str) -> Option<(String, String)> {
    let q_low = query.to_ascii_lowercase();
    let mut first: Option<(String, String)> = None;
    for blk in html.split("class=\"artist_preview__title\" href=\"").skip(1) {
        let Some(href_end) = blk.find('"') else {
            continue;
        };
        let href = decode_html_entities(&blk[..href_end]);
        if !href.starts_with("/artist_") {
            continue;
        }
        let Some(name_start) = blk[href_end..].find('>') else {
            continue;
        };
        let rest = &blk[href_end + name_start + 1..];
        let name_end = rest.find("</a>").unwrap_or(rest.len());
        let name = strip_html_tags(&decode_html_entities(&rest[..name_end]))
            .trim()
            .to_string();
        if name.to_ascii_lowercase() == q_low {
            return Some((href, name));
        }
        if first.is_none() {
            first = Some((href, name));
        }
    }
    first
}

fn strip_html_tags(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_tag = false;
    for ch in input.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out
}

/// Extrae el atributo `content="..."` de una etiqueta `<meta ... itemprop="prop" ...>`
/// leyendo cada etiqueta `<meta ...>` de forma aislada (nunca cruza hacia etiquetas previas).
fn extract_meta_content(row: &str, itemprop: &str) -> Option<String> {
    let needle = format!("itemprop=\"{itemprop}\"");
    for seg in row.split("<meta ").skip(1) {
        let tag_end = seg.find('>').unwrap_or(seg.len());
        let tag = &seg[..tag_end];
        if !tag.contains(&needle) {
            continue;
        }
        if let Some(val) = extract_between(tag, "content=\"", "\"") {
            let cleaned = strip_html_tags(&decode_html_entities(val))
                .trim()
                .to_string();
            if !cleaned.is_empty() && !cleaned.contains("itemprop=") {
                return Some(cleaned);
            }
        }
    }
    None
}

fn sanitize_field(raw: &str) -> String {
    let s = strip_html_tags(&decode_html_entities(raw));
    let s = s.split("\" itemprop=").next().unwrap_or(&s);
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn parse_songs(
    html: &str,
    default_poster: Option<&str>,
    default_album: &str,
    default_artist: &str,
    limit: usize,
) -> Vec<StreamingItem> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();

    for row in html.split("<tr class=\"song\"").skip(1) {
        let Some(rel) = extract_between(row, "rel=\"", "\"") else {
            continue;
        };
        if !is_valid_rel_hex(rel) || !seen.insert(rel.to_string()) {
            continue;
        }

        let title = extract_between(row, "itemprop=\"name\">", "<")
            .or_else(|| {
                extract_between(row, "song__name--search", "</a>")
                    .and_then(|s| s.rsplit_once('>').map(|(_, v)| v))
            })
            .map(sanitize_field)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Canción MP3".into());

        let artist = extract_meta_content(row, "byArtist")
            .or_else(|| {
                extract_between(row, "song__artist--search", "</a>")
                    .and_then(|s| s.rsplit_once('>').map(|(_, v)| v))
                    .map(sanitize_field)
            })
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| {
                if default_artist.is_empty() {
                    "Artista".into()
                } else {
                    default_artist.into()
                }
            });

        let album = extract_meta_content(row, "inAlbum")
            .or_else(|| {
                extract_between(row, "song__album--search", "</a>")
                    .and_then(|s| s.rsplit_once('>').map(|(_, v)| v))
                    .map(sanitize_field)
            })
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| default_album.to_string());

        let dur_ms = extract_between(row, "data-time=\"", "\"")
            .and_then(|s| s.parse::<u64>().ok())
            .map(|s| s * 1000);

        out.push(StreamingItem {
            id: format!("m3:{rel}"),
            source: "MusicMP3".into(),
            kind: StreamingKind::Track,
            title,
            artist,
            meta: if album.is_empty() {
                "MP3".into()
            } else {
                album
            },
            duration_ms: dur_ms,
            artwork_url: default_poster.map(ToString::to_string),
            stream_url: Some(format!("https://listen.musicmp3.ru/{rel}")),
            referer: Some(LISTEN_MP3_REFERER.into()),
            user_agent: Some(LISTEN_MP3_UA.into()),
        });
        if out.len() >= limit {
            break;
        }
    }
    out
}

fn check_html_usable(html: &str) -> Result<()> {
    let end = html
        .char_indices()
        .nth(4096)
        .map(|(idx, _)| idx)
        .unwrap_or(html.len());
    let head = html[..end].to_ascii_lowercase();
    if head.contains("just a moment")
        || head.contains("access denied")
        || head.contains("cf-browser-verification")
        || head.contains("captcha")
    {
        return Err(OnlineError::Http(
            "MusicMP3 solicitó verificación o bloqueó la solicitud".into(),
        ));
    }
    Ok(())
}

/// Búsqueda y navegación completa de MusicMP3:
/// - Con `query`: ignora cualquier filtro de género y combina la discografía completa del
///   artista coincidente (`Studio Albums`, `Singles / EP`, `Compilations`, `Lives`, `Remixes`),
///   álbumes encontrados (`all=albums`) y canciones (`all=songs`).
/// - Sin `query` y `category = None`: combina destacados + nuevos álbumes sin filtrar por género.
pub fn fetch_musicmp3_catalog_full(
    category: Option<MusicMp3Category>,
    query: Option<&str>,
    limit: usize,
) -> Result<Vec<StreamingItem>> {
    if let Some(q) = query.map(normalize_query).filter(|s| !s.is_empty()) {
        let mut combined = Vec::new();
        let mut seen = std::collections::HashSet::new();
        let enc = url_encode(&q);

        // 1. Página de artista completa (ej. Depeche Mode → 75 lanzamientos con secciones y años).
        let artists_url = format!("https://musicmp3.ru/search.html?text={enc}&all=artists");
        match get_text_with_referer(&artists_url, Some(MUSICMP3_REFERER)) {
            Ok(ar_html) => {
                if check_html_usable(&ar_html).is_ok()
                    && let Some((href, name)) = extract_artist_page_match(&ar_html, &q)
                {
                    let page_url = format!("https://musicmp3.ru{href}");
                    if let Ok(page_html) = get_text_with_referer(&page_url, Some(MUSICMP3_REFERER))
                        && check_html_usable(&page_html).is_ok()
                    {
                        for it in parse_artist_discography_html(&page_html, &name, limit) {
                            if seen.insert(it.id.clone()) {
                                combined.push(it);
                            }
                        }
                    }
                }
            }
            Err(e) => {
                // Si el primer request falla por timeout/red, salimos rápido para no bloquear al usuario.
                return Err(e);
            }
        }

        // 2. Álbumes que coincidan con el término (`all=albums`).
        let albums_url = format!("https://musicmp3.ru/search.html?text={enc}&all=albums");
        if let Ok(ahtml) = get_text_with_referer(&albums_url, Some(MUSICMP3_REFERER))
            && check_html_usable(&ahtml).is_ok()
        {
            for it in parse_albums(&ahtml, "", 40) {
                if seen.insert(it.id.clone()) {
                    combined.push(it);
                }
            }
        }

        // 3. Canciones directas (`all=songs`).
        let songs_url = format!("https://musicmp3.ru/search.html?text={enc}&all=songs");
        if let Ok(shtml) = get_text_with_referer(&songs_url, Some(MUSICMP3_REFERER))
            && check_html_usable(&shtml).is_ok()
        {
            for it in parse_songs(&shtml, None, "", "", 60) {
                if seen.insert(it.id.clone()) {
                    combined.push(it);
                }
            }
        }

        combined.truncate(limit);
        return Ok(combined);
    }

    match category {
        Some(cat) => {
            let url = format!("https://musicmp3.ru{}", cat.path());
            let html = get_text_with_referer(&url, Some(MUSICMP3_REFERER))?;
            check_html_usable(&html)?;
            Ok(parse_albums(&html, "", limit))
        }
        None => {
            let mut combined = Vec::new();
            let mut seen = std::collections::HashSet::new();
            for path in ["/new_albums.html", "/genres.html"] {
                let url = format!("https://musicmp3.ru{path}");
                if let Ok(html) = get_text_with_referer(&url, Some(MUSICMP3_REFERER))
                    && check_html_usable(&html).is_ok()
                {
                    for it in parse_albums(&html, "", limit) {
                        if seen.insert(it.id.clone()) {
                            combined.push(it);
                            if combined.len() >= limit {
                                return Ok(combined);
                            }
                        }
                    }
                }
            }
            Ok(combined)
        }
    }
}

pub fn fetch_musicmp3_catalog(
    category: MusicMp3Category,
    query: Option<&str>,
    limit: usize,
) -> Result<Vec<StreamingItem>> {
    fetch_musicmp3_catalog_full(Some(category), query, limit)
}

pub fn fetch_musicmp3_album_tracks(path_rel: &str, fallback_artist: &str, fallback_album: &str, fallback_poster: Option<&str>) -> Result<Vec<StreamingItem>> {
    let trimmed = path_rel.trim();
    let url = if let Some(rest) = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
    {
        let host = rest.split(['/', '?', '#']).next().unwrap_or("").to_ascii_lowercase();
        if host != "musicmp3.ru" && host != "www.musicmp3.ru" {
            return Err(OnlineError::Http("host no permitido para MusicMP3".into()));
        }
        format!("https://{rest}")
    } else if trimmed.starts_with('/') {
        format!("https://musicmp3.ru{trimmed}")
    } else {
        return Err(OnlineError::Http("ruta relativa de álbum inválida".into()));
    };
    let html = get_text_with_referer(&url, Some(MUSICMP3_REFERER))?;
    check_html_usable(&html)?;

    let cover = extract_between(&html, "class=\"album_report__image\"", ">")
        .and_then(|tag| extract_between(tag, "src=\"", "\""))
        .map(upgrade_cover)
        .filter(|u| u.starts_with("http://") || u.starts_with("https://"))
        .or_else(|| fallback_poster.map(ToString::to_string));

    Ok(parse_songs(
        &html,
        cover.as_deref(),
        fallback_album,
        fallback_artist,
        80,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_musicmp3_album_and_song_html() {
        let album_html = r#"<div class="album_report"><a class="album_report__link" href="/artist_abba__album_arrival.html"><img class="album_report__image" src="//files.musicmp3.ru/covers/1.jpg"/><span class="album_report__name">Arrival</span></a><span class="album_report__artist">ABBA</span><span class="album_report__date">1976</span></div>"#;
        let albs = parse_albums(album_html, "", 10);
        assert_eq!(albs.len(), 1);
        assert_eq!(albs[0].title, "Arrival");
        assert_eq!(albs[0].artist, "ABBA");
        assert_eq!(
            albs[0].artwork_url.as_deref(),
            Some("https://files.musicmp3.ru/covers/1.jpg")
        );

        let song_html = r#"<tr class="song"><td class="song__play_button"><a class="player__play_btn js_play_btn" rel="3e79dfa45a604b41"></a></td><td itemprop="name">Dancing Queen</td><meta content="ABBA" itemprop="byArtist"/><span data-time="230">3:50</span></tr>"#;
        let songs = parse_songs(song_html, None, "Arrival", "ABBA", 10);
        assert_eq!(songs.len(), 1);
        assert_eq!(songs[0].title, "Dancing Queen");
        assert_eq!(songs[0].duration_ms, Some(230_000));
        assert_eq!(
            songs[0].stream_url.as_deref(),
            Some("https://listen.musicmp3.ru/3e79dfa45a604b41")
        );
    }

    #[test]
    fn parses_musicmp3_multi_meta_row_without_leaking_html() {
        let row = r##"<tr class="song" id="track2"><td class="song__play_button"><a class="player__play_btn js_play_btn" href="#" rel="0769ad3e0cf051f4"/></td><td class="song__name"><meta content="https://musicmp3.ru/artist_gnarls-barkley__album_st-elsewhere.html#2" itemprop="url"/><meta content="PT00H02M59S" itemprop="duration"/><meta content="St. Elsewhere" itemprop="inAlbum"/><meta content="Gnarls Barkley" itemprop="byArtist"/><span itemprop="name">Crazy</span><div class="jp-seek-bar" data-time="179"></div></td></tr>"##;
        let songs = parse_songs(row, None, "", "", 10);
        assert_eq!(songs.len(), 1);
        assert_eq!(songs[0].title, "Crazy");
        assert_eq!(songs[0].artist, "Gnarls Barkley");
        assert_eq!(songs[0].meta, "St. Elsewhere");
        assert_eq!(songs[0].duration_ms, Some(179_000));
        assert!(!songs[0].artist.contains("itemprop"));
    }

    #[test]
    fn parses_musicmp3_artist_sections_and_year() {
        let html = r#"<h1 class="page_title__h1"><div>Depeche Mode</div></h1><div class="page_section"><h2 class="page_subtitle marked_left">Biography</h2><p>bio</p></div><div class="page_section"><h2 class="page_subtitle marked_left">Studio Albums</h2><div class="album_report"><a class="album_report__link" href="/artist_depeche-mode__album_violator.html"><img class="album_report__image" src="https://files.musicmp3.ru/covers/v.jpg"/><span class="album_report__name">Violator</span></a><span class="album_report__date">1990</span></div></div><div class="page_section"><h2 class="page_subtitle marked_left">Singles</h2><div class="album_report"><a class="album_report__link" href="/artist_depeche-mode__album_enjoy-the-silence-single.html"><span class="album_report__name">Enjoy the Silence</span></a><span class="album_report__date">1990</span></div></div><div class="page_section"><h2 class="page_subtitle marked_left">Compilation albums</h2><div class="album_report"><a class="album_report__link" href="/artist_depeche-mode__album_best-of.html"><span class="album_report__name">The Best Of</span></a><span class="album_report__date">2006</span></div></div>"#;
        let items = parse_artist_discography_html(html, "Depeche Mode", 20);
        assert_eq!(items.len(), 3);
        assert_eq!(classify_streaming_item(&items[0]), ReleaseCategory::StudioAlbum);
        assert_eq!(extract_item_year(&items[0]), Some(1990));
        assert_eq!(classify_streaming_item(&items[1]), ReleaseCategory::SingleEp);
        assert_eq!(classify_streaming_item(&items[2]), ReleaseCategory::Compilation);
        assert_eq!(extract_item_year(&items[2]), Some(2006));
    }

    #[test]
    fn extracts_exact_artist_match_from_search() {
        let html = r#"<li class="artist_preview"><a class="artist_preview__title" href="/artist_depeche-tribute.html">Depeche Tribute</a></li><li class="artist_preview"><a class="artist_preview__title" href="/artist_depeche-mode.html">Depeche Mode</a></li>"#;
        let m = extract_artist_page_match(html, "Depeche Mode");
        assert_eq!(m, Some(("/artist_depeche-mode.html".into(), "Depeche Mode".into())));
    }
}
