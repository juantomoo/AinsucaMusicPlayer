use std::collections::HashMap;
use std::path::PathBuf;

use ainsuca_library::LibraryDb;

use crate::i18n::LangPref;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemePreset {
    ObsidianAmber,
    OledPure,
    EmeraldNight,
    DeepViolet,
    SlateCool,
    WarmSepia,
}

impl ThemePreset {
    pub const ALL: [ThemePreset; 6] = [
        ThemePreset::ObsidianAmber,
        ThemePreset::OledPure,
        ThemePreset::EmeraldNight,
        ThemePreset::DeepViolet,
        ThemePreset::SlateCool,
        ThemePreset::WarmSepia,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ThemePreset::ObsidianAmber => "Obsidian",
            ThemePreset::OledPure => "OLED puro",
            ThemePreset::EmeraldNight => "Esmeralda",
            ThemePreset::DeepViolet => "Amatista",
            ThemePreset::SlateCool => "Pizarra",
            ThemePreset::WarmSepia => "Sepia oscuro",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            ThemePreset::ObsidianAmber => "obsidian",
            ThemePreset::OledPure => "oled",
            ThemePreset::EmeraldNight => "emerald",
            ThemePreset::DeepViolet => "violet",
            ThemePreset::SlateCool => "slate",
            ThemePreset::WarmSepia => "sepia",
        }
    }

    pub fn from_key(s: &str) -> Self {
        match s {
            "oled" => ThemePreset::OledPure,
            "emerald" => ThemePreset::EmeraldNight,
            "violet" => ThemePreset::DeepViolet,
            "slate" => ThemePreset::SlateCool,
            "sepia" => ThemePreset::WarmSepia,
            _ => ThemePreset::ObsidianAmber,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccentPreset {
    Amber,
    Emerald,
    Coral,
    Violet,
    Cyan,
    Cream,
}

impl AccentPreset {
    pub const ALL: [AccentPreset; 6] = [
        AccentPreset::Amber,
        AccentPreset::Emerald,
        AccentPreset::Coral,
        AccentPreset::Violet,
        AccentPreset::Cyan,
        AccentPreset::Cream,
    ];

    pub fn label(self) -> &'static str {
        match self {
            AccentPreset::Amber => "Ámbar",
            AccentPreset::Emerald => "Esmeralda",
            AccentPreset::Coral => "Coral",
            AccentPreset::Violet => "Violeta",
            AccentPreset::Cyan => "Cian",
            AccentPreset::Cream => "Crema",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            AccentPreset::Amber => "amber",
            AccentPreset::Emerald => "emerald",
            AccentPreset::Coral => "coral",
            AccentPreset::Violet => "violet",
            AccentPreset::Cyan => "cyan",
            AccentPreset::Cream => "cream",
        }
    }

    pub fn from_key(s: &str) -> Self {
        match s {
            "emerald" => AccentPreset::Emerald,
            "coral" => AccentPreset::Coral,
            "violet" => AccentPreset::Violet,
            "cyan" => AccentPreset::Cyan,
            "cream" => AccentPreset::Cream,
            _ => AccentPreset::Amber,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardStyle {
    Open,
    Tonal,
    Bordered,
}

impl CardStyle {
    pub const ALL: [CardStyle; 3] = [CardStyle::Open, CardStyle::Tonal, CardStyle::Bordered];

    pub fn label(self) -> &'static str {
        match self {
            CardStyle::Open => "Abierto",
            CardStyle::Tonal => "Tonal",
            CardStyle::Bordered => "Borde fino",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            CardStyle::Open => "open",
            CardStyle::Tonal => "tonal",
            CardStyle::Bordered => "bordered",
        }
    }

    pub fn from_key(s: &str) -> Self {
        match s {
            "open" => CardStyle::Open,
            "bordered" => CardStyle::Bordered,
            _ => CardStyle::Tonal,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CornerRadius {
    Sharp,
    Normal,
    Soft,
}

impl CornerRadius {
    pub const ALL: [CornerRadius; 3] = [CornerRadius::Sharp, CornerRadius::Normal, CornerRadius::Soft];

    pub fn label(self) -> &'static str {
        match self {
            CornerRadius::Sharp => "Agudo",
            CornerRadius::Normal => "Normal",
            CornerRadius::Soft => "Suave",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            CornerRadius::Sharp => "sharp",
            CornerRadius::Normal => "normal",
            CornerRadius::Soft => "soft",
        }
    }

    pub fn from_key(s: &str) -> Self {
        match s {
            "sharp" => CornerRadius::Sharp,
            "soft" => CornerRadius::Soft,
            _ => CornerRadius::Normal,
        }
    }

    pub fn scale(self) -> f32 {
        match self {
            CornerRadius::Sharp => 0.45,
            CornerRadius::Normal => 1.0,
            CornerRadius::Soft => 1.45,
        }
    }
}

#[derive(Debug, Clone)]
pub struct UiSettings {
    pub language: LangPref,
    pub theme_preset: ThemePreset,
    pub accent_preset: AccentPreset,
    pub card_style: CardStyle,
    pub corner_radius: CornerRadius,
    pub font_scale: f32,
    pub backdrop_enabled: bool,
    /// Oscuridad extra sobre el fondo ambiental (0.35 = suave, 0.78 = oscuro óptimo, 0.95 = casi negro).
    pub backdrop_darkness: f32,
    /// Intensidad de los halos de color del fondo Obsidian (0.0 = apagado).
    pub halo_intensity: f32,
    pub music_dir: String,
    pub music_dirs: Vec<String>,
    pub downloads_dir: String,
    pub skip_on_dislike: bool,
    pub party_mode_mix: bool,
}

pub fn default_music_dir() -> String {
    if let Ok(xdg) = std::env::var("XDG_MUSIC_DIR")
        && !xdg.is_empty()
        && PathBuf::from(&xdg).is_dir()
    {
        return xdg;
    }
    #[cfg(windows)]
    {
        if let Ok(profile) = std::env::var("USERPROFILE")
            && !profile.is_empty()
        {
            let m = PathBuf::from(profile).join("Music");
            if m.is_dir() {
                return m.to_string_lossy().into_owned();
            }
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        let base = PathBuf::from(&home);
        for candidate in [
            base.join("Datos/Datos Juan/Music"),
            base.join("Música"),
            base.join("Music"),
        ] {
            if candidate.is_dir() {
                return candidate.to_string_lossy().into_owned();
            }
        }
    }
    String::new()
}

pub fn default_downloads_dir() -> String {
    if let Ok(xdg) = std::env::var("XDG_DOWNLOAD_DIR")
        && !xdg.is_empty()
    {
        return xdg;
    }
    #[cfg(windows)]
    {
        if let Ok(profile) = std::env::var("USERPROFILE")
            && !profile.is_empty()
        {
            return PathBuf::from(profile).join("Downloads").to_string_lossy().into_owned();
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        let d = PathBuf::from(&home).join("Descargas");
        if d.is_dir() {
            return d.to_string_lossy().into_owned();
        }
        return PathBuf::from(home).join("Downloads").to_string_lossy().into_owned();
    }
    "Downloads".into()
}

impl Default for UiSettings {
    fn default() -> Self {
        let def_dir = default_music_dir();
        let music_dirs = if def_dir.is_empty() {
            Vec::new()
        } else {
            vec![def_dir.clone()]
        };
        Self {
            language: LangPref::Auto,
            theme_preset: ThemePreset::ObsidianAmber,
            accent_preset: AccentPreset::Amber,
            card_style: CardStyle::Tonal,
            corner_radius: CornerRadius::Normal,
            font_scale: 1.0,
            backdrop_enabled: true,
            backdrop_darkness: 0.78,
            halo_intensity: 0.42,
            music_dir: def_dir,
            music_dirs,
            downloads_dir: default_downloads_dir(),
            skip_on_dislike: true,
            party_mode_mix: false,
        }
    }
}

impl UiSettings {
    pub fn reset_appearance(&mut self) {
        let def = Self::default();
        self.theme_preset = def.theme_preset;
        self.accent_preset = def.accent_preset;
        self.card_style = def.card_style;
        self.corner_radius = def.corner_radius;
        self.font_scale = def.font_scale;
        self.backdrop_enabled = def.backdrop_enabled;
        self.backdrop_darkness = def.backdrop_darkness;
        self.halo_intensity = def.halo_intensity;
    }

    pub fn load_from_db(db: &LibraryDb) -> Self {
        let map: HashMap<String, String> = db.get_all_settings().unwrap_or_default();
        let mut s = Self::default();
        if let Some(v) = map.get("ui.lang") {
            s.language = LangPref::from_key(v);
        }
        if let Some(v) = map.get("ui.theme") {
            s.theme_preset = ThemePreset::from_key(v);
        }
        if let Some(v) = map.get("ui.accent") {
            s.accent_preset = AccentPreset::from_key(v);
        }
        if let Some(v) = map.get("ui.card_style") {
            s.card_style = CardStyle::from_key(v);
        }
        if let Some(v) = map.get("ui.radius") {
            s.corner_radius = CornerRadius::from_key(v);
        }
        if let Some(v) = map.get("ui.font_scale").and_then(|x| x.parse::<f32>().ok()) {
            s.font_scale = v.clamp(0.88, 1.25);
        }
        if let Some(v) = map.get("ui.backdrop_enabled") {
            s.backdrop_enabled = v != "0" && v != "false";
        }
        if let Some(v) = map.get("ui.backdrop_darkness").and_then(|x| x.parse::<f32>().ok()) {
            s.backdrop_darkness = v.clamp(0.35, 0.96);
        }
        if let Some(v) = map.get("ui.halo_intensity").and_then(|x| x.parse::<f32>().ok()) {
            s.halo_intensity = v.clamp(0.0, 1.0);
        }
        if let Some(raw_dirs) = map.get("paths.music_dirs")
            && let Ok(parsed) = serde_json::from_str::<Vec<String>>(raw_dirs)
        {
            s.music_dirs = parsed
                .into_iter()
                .map(|d| d.trim().to_string())
                .filter(|d| !d.is_empty())
                .collect();
            s.music_dir = s.music_dirs.first().cloned().unwrap_or_default();
        } else if let Some(v) = map.get("paths.music_dir").filter(|x| !x.trim().is_empty()) {
            s.music_dir = v.clone();
            s.music_dirs = vec![v.clone()];
        }
        if let Some(v) = map.get("paths.downloads_dir").filter(|x| !x.trim().is_empty()) {
            s.downloads_dir = v.clone();
        }
        if let Some(v) = map.get("taste.skip_on_dislike") {
            s.skip_on_dislike = v != "0" && v != "false";
        }
        if let Some(v) = map.get("taste.party_mode_mix") {
            s.party_mode_mix = v == "1" || v == "true";
        }
        s
    }

    pub fn save_to_db(&self, db: &mut LibraryDb) {
        let primary_dir = self.music_dirs.first().cloned().unwrap_or_default();
        let dirs_json = serde_json::to_string(&self.music_dirs).unwrap_or_else(|_| "[]".into());
        let pairs: Vec<(&str, String)> = vec![
            ("ui.lang", self.language.key().to_string()),
            ("ui.theme", self.theme_preset.key().to_string()),
            ("ui.accent", self.accent_preset.key().to_string()),
            ("ui.card_style", self.card_style.key().to_string()),
            ("ui.radius", self.corner_radius.key().to_string()),
            ("ui.font_scale", format!("{:.2}", self.font_scale)),
            (
                "ui.backdrop_enabled",
                if self.backdrop_enabled { "1" } else { "0" }.to_string(),
            ),
            ("ui.backdrop_darkness", format!("{:.2}", self.backdrop_darkness)),
            ("ui.halo_intensity", format!("{:.2}", self.halo_intensity)),
            ("paths.music_dir", primary_dir),
            ("paths.music_dirs", dirs_json),
            ("paths.downloads_dir", self.downloads_dir.clone()),
            (
                "taste.skip_on_dislike",
                if self.skip_on_dislike { "1" } else { "0" }.to_string(),
            ),
            (
                "taste.party_mode_mix",
                if self.party_mode_mix { "1" } else { "0" }.to_string(),
            ),
        ];
        let _ = db.set_settings_batch(&pairs);
    }
}
