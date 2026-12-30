#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueueTab {
    Queue,
    Playlists,
    Suggested,
    Downloads,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlbumSort {
    AlbumAsc,
    ArtistAsc,
    YearDesc,
    YearAsc,
    TracksDesc,
    DurationDesc,
}

impl AlbumSort {
    pub const ALL: [AlbumSort; 6] = [
        AlbumSort::AlbumAsc,
        AlbumSort::ArtistAsc,
        AlbumSort::YearDesc,
        AlbumSort::YearAsc,
        AlbumSort::TracksDesc,
        AlbumSort::DurationDesc,
    ];
    pub fn label(self) -> &'static str {
        match self {
            AlbumSort::AlbumAsc => "A-Z",
            AlbumSort::ArtistAsc => "Artista",
            AlbumSort::YearDesc => "Año ↓",
            AlbumSort::YearAsc => "Año ↑",
            AlbumSort::TracksDesc => "Pistas",
            AlbumSort::DurationDesc => "Duración",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlbumFilter {
    All,
    Flac,
    Mp3,
    WithCover,
}

impl AlbumFilter {
    pub const ALL: [AlbumFilter; 4] = [
        AlbumFilter::All,
        AlbumFilter::Flac,
        AlbumFilter::Mp3,
        AlbumFilter::WithCover,
    ];
    pub fn label(self) -> &'static str {
        match self {
            AlbumFilter::All => "Todos",
            AlbumFilter::Flac => "FLAC",
            AlbumFilter::Mp3 => "MP3",
            AlbumFilter::WithCover => "Con portada",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackSort {
    ArtistAsc,
    TitleAsc,
    AlbumAsc,
    DurationDesc,
    PlaysDesc,
    YearDesc,
}

impl TrackSort {
    pub const ALL: [TrackSort; 6] = [
        TrackSort::ArtistAsc,
        TrackSort::TitleAsc,
        TrackSort::AlbumAsc,
        TrackSort::DurationDesc,
        TrackSort::PlaysDesc,
        TrackSort::YearDesc,
    ];
    pub fn label(self) -> &'static str {
        match self {
            TrackSort::ArtistAsc => "Artista",
            TrackSort::TitleAsc => "Título",
            TrackSort::AlbumAsc => "Álbum",
            TrackSort::DurationDesc => "Duración",
            TrackSort::PlaysDesc => "Más oídas",
            TrackSort::YearDesc => "Año ↓",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackFilter {
    All,
    Flac,
    Mp3,
    WithRg,
    WithMood,
}

impl TrackFilter {
    pub const ALL: [TrackFilter; 5] = [
        TrackFilter::All,
        TrackFilter::Flac,
        TrackFilter::Mp3,
        TrackFilter::WithRg,
        TrackFilter::WithMood,
    ];
    pub fn label(self) -> &'static str {
        match self {
            TrackFilter::All => "Todas",
            TrackFilter::Flac => "FLAC",
            TrackFilter::Mp3 => "MP3",
            TrackFilter::WithRg => "ReplayGain",
            TrackFilter::WithMood => "Moodbar",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArtistSort {
    NameAsc,
    TracksDesc,
    AlbumsDesc,
    DurationDesc,
}

impl ArtistSort {
    pub const ALL: [ArtistSort; 4] = [
        ArtistSort::NameAsc,
        ArtistSort::TracksDesc,
        ArtistSort::AlbumsDesc,
        ArtistSort::DurationDesc,
    ];
    pub fn label(self) -> &'static str {
        match self {
            ArtistSort::NameAsc => "A-Z",
            ArtistSort::TracksDesc => "Canciones",
            ArtistSort::AlbumsDesc => "Álbumes",
            ArtistSort::DurationDesc => "Duración",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RadioSort {
    Default,
    NameAsc,
    BitrateDesc,
}

impl RadioSort {
    pub const ALL: [RadioSort; 3] = [RadioSort::Default, RadioSort::NameAsc, RadioSort::BitrateDesc];
    pub fn label(self) -> &'static str {
        match self {
            RadioSort::Default => "Destacadas",
            RadioSort::NameAsc => "A-Z",
            RadioSort::BitrateDesc => "Calidad",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamFilter {
    All,
    Albums,
    SinglesEp,
    Compilations,
    LiveRemix,
    Tracks,
}

impl StreamFilter {
    pub const ALL: [StreamFilter; 6] = [
        StreamFilter::All,
        StreamFilter::Albums,
        StreamFilter::SinglesEp,
        StreamFilter::Compilations,
        StreamFilter::LiveRemix,
        StreamFilter::Tracks,
    ];
    pub fn label(self) -> &'static str {
        match self {
            StreamFilter::All => "Todo",
            StreamFilter::Albums => "Álbumes",
            StreamFilter::SinglesEp => "Sencillos / EP",
            StreamFilter::Compilations => "Compilaciones",
            StreamFilter::LiveRemix => "Vivo / Remix",
            StreamFilter::Tracks => "Canciones",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamSort {
    Relevance,
    YearDesc,
    YearAsc,
    TitleAsc,
    DurationDesc,
}

impl StreamSort {
    pub const ALL: [StreamSort; 5] = [
        StreamSort::Relevance,
        StreamSort::YearDesc,
        StreamSort::YearAsc,
        StreamSort::TitleAsc,
        StreamSort::DurationDesc,
    ];
    pub fn label(self) -> &'static str {
        match self {
            StreamSort::Relevance => "Relevancia",
            StreamSort::YearDesc => "Año ↓",
            StreamSort::YearAsc => "Año ↑",
            StreamSort::TitleAsc => "A-Z",
            StreamSort::DurationDesc => "Duración",
        }
    }
}

/// Sanitiza un nombre para usarlo de forma segura como archivo/carpeta en Linux/Android/Windows.
pub fn sanitize_filename(raw: &str, fallback: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '\0' => '_',
            c if c.is_control() => ' ',
            other => other,
        })
        .collect();
    let trimmed = cleaned
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim_matches('.')
        .trim()
        .to_string();
    if trimmed.is_empty() {
        fallback.to_string()
    } else {
        trimmed.chars().take(96).collect()
    }
}
