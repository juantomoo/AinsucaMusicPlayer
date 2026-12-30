use std::sync::{OnceLock, RwLock};

use iced::widget::{button, container, scrollable, slider, text_input};
use iced::{Background, Border, Color, Shadow, Theme, Vector};

use crate::settings::{AccentPreset, CardStyle, ThemePreset, UiSettings};

// Constantes semánticas de texto y estado (el acento y el fondo son dinámicos según `UiSettings`).
pub const TEXT_PRIMARY: Color = Color::from_rgb(0.969, 0.957, 0.937); // #F7F4EF
pub const TEXT_SECONDARY: Color = Color::from_rgba(0.949, 0.925, 0.886, 0.70);
pub const TEXT_MUTED: Color = Color::from_rgba(0.949, 0.925, 0.886, 0.42);
pub const ACCENT_EMERALD: Color = Color::from_rgb(0.204, 0.827, 0.600); // #34D399
pub const ACCENT_CORAL: Color = Color::from_rgb(0.973, 0.443, 0.443); // #F87171
pub const INK_ON_LIGHT: Color = Color::from_rgb(0.047, 0.040, 0.032);

#[derive(Debug, Clone, Copy)]
pub struct ThemeState {
    pub bg_base: Color,
    pub bg_dock: Color,
    pub bg_player: Color,
    pub bg_surface: Color,
    pub bg_surface_hover: Color,
    pub bg_input: Color,
    pub bg_hero: Color,
    pub bg_drawer: Color,
    pub hairline: Color,
    pub halo_primary: Color,
    pub halo_secondary: Color,
    pub halo_intensity: f32,
    pub accent: Color,
    pub accent_light: Color,
    pub card_style: CardStyle,
    pub radius_scale: f32,
    pub font_scale: f32,
}

impl Default for ThemeState {
    fn default() -> Self {
        Self::from_settings(&UiSettings::default())
    }
}

impl ThemeState {
    pub fn from_settings(s: &UiSettings) -> Self {
        let (bg_base, bg_dock, bg_player, bg_hero, bg_drawer, halo_secondary) =
            match s.theme_preset {
                ThemePreset::ObsidianAmber => (
                    Color::from_rgb(0.024, 0.022, 0.018),
                    Color::from_rgba(0.055, 0.049, 0.040, 0.82),
                    Color::from_rgba(0.038, 0.033, 0.027, 0.92),
                    Color::from_rgba(0.11, 0.088, 0.058, 0.56),
                    Color::from_rgba(0.035, 0.030, 0.024, 0.82),
                    Color::from_rgb(0.45, 0.25, 0.72),
                ),
                ThemePreset::OledPure => (
                    Color::from_rgb(0.0, 0.0, 0.0),
                    Color::from_rgba(0.025, 0.025, 0.027, 0.90),
                    Color::from_rgba(0.015, 0.015, 0.018, 0.96),
                    Color::from_rgba(0.055, 0.055, 0.060, 0.75),
                    Color::from_rgba(0.018, 0.018, 0.020, 0.90),
                    Color::from_rgb(0.18, 0.18, 0.22),
                ),
                ThemePreset::EmeraldNight => (
                    Color::from_rgb(0.016, 0.030, 0.027),
                    Color::from_rgba(0.035, 0.062, 0.055, 0.84),
                    Color::from_rgba(0.022, 0.042, 0.038, 0.94),
                    Color::from_rgba(0.05, 0.11, 0.09, 0.58),
                    Color::from_rgba(0.020, 0.038, 0.034, 0.84),
                    Color::from_rgb(0.10, 0.45, 0.42),
                ),
                ThemePreset::DeepViolet => (
                    Color::from_rgb(0.026, 0.018, 0.038),
                    Color::from_rgba(0.055, 0.038, 0.078, 0.84),
                    Color::from_rgba(0.036, 0.025, 0.052, 0.94),
                    Color::from_rgba(0.10, 0.065, 0.145, 0.56),
                    Color::from_rgba(0.032, 0.022, 0.046, 0.84),
                    Color::from_rgb(0.55, 0.22, 0.78),
                ),
                ThemePreset::SlateCool => (
                    Color::from_rgb(0.024, 0.030, 0.042),
                    Color::from_rgba(0.050, 0.062, 0.085, 0.84),
                    Color::from_rgba(0.032, 0.040, 0.058, 0.94),
                    Color::from_rgba(0.075, 0.098, 0.135, 0.58),
                    Color::from_rgba(0.028, 0.036, 0.052, 0.84),
                    Color::from_rgb(0.18, 0.42, 0.72),
                ),
                ThemePreset::WarmSepia => (
                    Color::from_rgb(0.042, 0.031, 0.022),
                    Color::from_rgba(0.082, 0.062, 0.045, 0.84),
                    Color::from_rgba(0.058, 0.043, 0.031, 0.94),
                    Color::from_rgba(0.145, 0.102, 0.068, 0.58),
                    Color::from_rgba(0.052, 0.038, 0.027, 0.84),
                    Color::from_rgb(0.58, 0.34, 0.18),
                ),
            };

        let (accent, accent_light) = match s.accent_preset {
            AccentPreset::Amber => (
                Color::from_rgb(0.961, 0.620, 0.043),
                Color::from_rgb(0.988, 0.804, 0.369),
            ),
            AccentPreset::Emerald => (
                Color::from_rgb(0.145, 0.780, 0.545),
                Color::from_rgb(0.420, 0.910, 0.720),
            ),
            AccentPreset::Coral => (
                Color::from_rgb(0.955, 0.390, 0.390),
                Color::from_rgb(0.992, 0.610, 0.580),
            ),
            AccentPreset::Violet => (
                Color::from_rgb(0.659, 0.333, 0.969),
                Color::from_rgb(0.795, 0.580, 0.990),
            ),
            AccentPreset::Cyan => (
                Color::from_rgb(0.150, 0.745, 0.895),
                Color::from_rgb(0.480, 0.870, 0.970),
            ),
            AccentPreset::Cream => (
                Color::from_rgb(0.945, 0.915, 0.855),
                Color::from_rgb(0.990, 0.975, 0.945),
            ),
        };

        let bg_surface = match s.card_style {
            CardStyle::Open => Color::from_rgba(1.0, 0.97, 0.92, 0.018),
            CardStyle::Tonal => Color::from_rgba(1.0, 0.97, 0.92, 0.042),
            CardStyle::Bordered => Color::from_rgba(1.0, 0.97, 0.92, 0.032),
        };

        Self {
            bg_base,
            bg_dock,
            bg_player,
            bg_surface,
            bg_surface_hover: Color::from_rgba(1.0, 0.97, 0.92, 0.088),
            bg_input: Color::from_rgba(1.0, 0.97, 0.92, 0.062),
            bg_hero,
            bg_drawer,
            hairline: Color::from_rgba(1.0, 1.0, 1.0, 0.075),
            halo_primary: accent,
            halo_secondary,
            halo_intensity: s.halo_intensity,
            accent,
            accent_light,
            card_style: s.card_style,
            radius_scale: s.corner_radius.scale(),
            font_scale: s.font_scale,
        }
    }
}

fn state_lock() -> &'static RwLock<ThemeState> {
    static CELL: OnceLock<RwLock<ThemeState>> = OnceLock::new();
    CELL.get_or_init(|| RwLock::new(ThemeState::default()))
}

pub fn apply_settings(s: &UiSettings) {
    if let Ok(mut g) = state_lock().write() {
        *g = ThemeState::from_settings(s);
    }
}

pub fn current() -> ThemeState {
    state_lock().read().map(|g| *g).unwrap_or_default()
}

pub fn bg_base() -> Color {
    current().bg_base
}

pub fn accent() -> Color {
    current().accent
}

pub fn color_to_hex(c: Color) -> String {
    let r = (c.r.clamp(0.0, 1.0) * 255.0).round() as u8;
    let g = (c.g.clamp(0.0, 1.0) * 255.0).round() as u8;
    let b = (c.b.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{r:02X}{g:02X}{b:02X}")
}

pub fn splash_overlay_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(bg_base())),
        border: Border::default(),
        ..Default::default()
    }
}

pub fn tooltip_box_style(_theme: &Theme) -> container::Style {
    let st = current();
    container::Style {
        background: Some(Background::Color(Color { a: 0.96, ..st.bg_drawer })),
        border: Border {
            color: Color { a: 0.22, ..st.accent },
            width: 0.9,
            radius: rad(8.0, &st).into(),
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.65),
            offset: Vector::new(0.0, 4.0),
            blur_radius: 14.0,
        },
        ..Default::default()
    }
}

pub fn accent_light() -> Color {
    current().accent_light
}

pub fn fs(base: f32) -> f32 {
    (base * current().font_scale).clamp(8.5, 44.0)
}

fn rad(base: f32, st: &ThemeState) -> f32 {
    (base * st.radius_scale).clamp(2.0, 32.0)
}

pub fn app_theme() -> Theme {
    let st = current();
    Theme::custom(
        "Ainsuca Obsidian".to_string(),
        iced::theme::Palette {
            background: st.bg_base,
            text: TEXT_PRIMARY,
            primary: st.accent,
            success: ACCENT_EMERALD,
            warning: st.accent_light,
            danger: ACCENT_CORAL,
        },
    )
}

pub fn floating_dock_style(_theme: &Theme) -> container::Style {
    let st = current();
    container::Style {
        background: Some(Background::Color(st.bg_dock)),
        border: Border {
            color: st.hairline,
            width: if st.card_style == CardStyle::Open {
                0.0
            } else {
                0.75
            },
            radius: rad(22.0, &st).into(),
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.40),
            offset: Vector::new(0.0, 8.0),
            blur_radius: 26.0,
        },
        ..Default::default()
    }
}

pub fn shell_panel_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::TRANSPARENT)),
        border: Border::default(),
        ..Default::default()
    }
}

pub fn floating_player_style(_theme: &Theme) -> container::Style {
    let st = current();
    container::Style {
        background: Some(Background::Color(st.bg_player)),
        border: Border {
            color: st.hairline,
            width: 0.75,
            radius: rad(18.0, &st).into(),
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.55),
            offset: Vector::new(0.0, 6.0),
            blur_radius: 24.0,
        },
        ..Default::default()
    }
}

pub fn bento_card_style(_theme: &Theme) -> container::Style {
    let st = current();
    container::Style {
        background: Some(Background::Color(st.bg_surface)),
        border: Border {
            color: st.hairline,
            width: if st.card_style == CardStyle::Bordered {
                0.85
            } else {
                0.0
            },
            radius: rad(15.0, &st).into(),
        },
        ..Default::default()
    }
}

pub fn modal_card_style(_theme: &Theme) -> container::Style {
    let st = current();
    container::Style {
        background: Some(Background::Color(Color {
            a: 0.96,
            ..st.bg_drawer
        })),
        border: Border {
            color: st.hairline,
            width: 1.0,
            radius: rad(18.0, &st).into(),
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.72),
            offset: Vector::new(0.0, 14.0),
            blur_radius: 38.0,
        },
        ..Default::default()
    }
}

pub fn info_drawer_style(_theme: &Theme) -> container::Style {
    let st = current();
    container::Style {
        background: Some(Background::Color(st.bg_drawer)),
        border: Border {
            color: st.hairline,
            width: if st.card_style == CardStyle::Open {
                0.0
            } else {
                0.75
            },
            radius: rad(18.0, &st).into(),
        },
        ..Default::default()
    }
}

pub fn hero_card_style(_theme: &Theme) -> container::Style {
    let st = current();
    container::Style {
        background: Some(Background::Color(st.bg_hero)),
        border: Border {
            color: st.hairline,
            width: if st.card_style == CardStyle::Bordered {
                0.85
            } else {
                0.0
            },
            radius: rad(20.0, &st).into(),
        },
        ..Default::default()
    }
}

pub fn scrim_overlay_style(darkness: f32) -> impl Fn(&Theme) -> container::Style {
    let a = darkness.clamp(0.0, 0.96);
    move |_theme: &Theme| container::Style {
        background: Some(Background::Color(Color::from_rgba(0.01, 0.01, 0.012, a))),
        ..Default::default()
    }
}

pub fn pill_container_style(color: Color) -> impl Fn(&Theme) -> container::Style {
    move |_theme: &Theme| {
        let st = current();
        container::Style {
            background: Some(Background::Color(Color { a: 0.14, ..color })),
            border: Border {
                radius: rad(6.0, &st).into(),
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

pub fn glass_chip_style(_theme: &Theme) -> container::Style {
    let st = current();
    container::Style {
        background: Some(Background::Color(st.bg_input)),
        border: Border {
            radius: rad(11.0, &st).into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

pub fn dock_button_style(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme: &Theme, status: button::Status| {
        let st = current();
        let bg = if active {
            Color {
                a: 0.18,
                ..st.accent
            }
        } else {
            match status {
                button::Status::Hovered => Color::from_rgba(1.0, 1.0, 1.0, 0.06),
                button::Status::Pressed => Color::from_rgba(1.0, 1.0, 1.0, 0.11),
                _ => Color::TRANSPARENT,
            }
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: if active || status == button::Status::Hovered {
                TEXT_PRIMARY
            } else {
                TEXT_SECONDARY
            },
            border: Border {
                radius: rad(13.0, &st).into(),
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

pub fn filter_pill_style(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme: &Theme, status: button::Status| {
        let st = current();
        let bg = if active {
            TEXT_PRIMARY
        } else {
            match status {
                button::Status::Hovered => st.bg_surface_hover,
                button::Status::Pressed => Color::from_rgba(1.0, 1.0, 1.0, 0.12),
                _ => Color::TRANSPARENT,
            }
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: if active { INK_ON_LIGHT } else { TEXT_SECONDARY },
            border: Border {
                radius: rad(10.0, &st).into(),
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

pub fn hero_cta_button_style(_theme: &Theme, status: button::Status) -> button::Style {
    let st = current();
    let bg = match status {
        button::Status::Hovered => Color::from_rgb(1.0, 0.99, 0.97),
        button::Status::Pressed => Color::from_rgb(0.88, 0.85, 0.80),
        _ => TEXT_PRIMARY,
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: INK_ON_LIGHT,
        border: Border {
            radius: rad(11.0, &st).into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

pub fn play_circle_style(_theme: &Theme, status: button::Status) -> button::Style {
    let st = current();
    let bg = match status {
        button::Status::Hovered => st.accent_light,
        button::Status::Pressed => st.accent,
        _ => TEXT_PRIMARY,
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: INK_ON_LIGHT,
        border: Border {
            radius: 999.0.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

pub fn ghost_icon_button_style(_theme: &Theme, status: button::Status) -> button::Style {
    let st = current();
    let bg = match status {
        button::Status::Hovered => st.bg_surface_hover,
        button::Status::Pressed => Color::from_rgba(1.0, 1.0, 1.0, 0.14),
        _ => Color::TRANSPARENT,
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: if status == button::Status::Hovered {
            TEXT_PRIMARY
        } else {
            TEXT_SECONDARY
        },
        border: Border {
            radius: rad(10.0, &st).into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

pub fn lyric_line_button_style(_theme: &Theme, status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Hovered => Color::from_rgba(1.0, 1.0, 1.0, 0.05),
        _ => Color::TRANSPARENT,
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: TEXT_PRIMARY,
        border: Border {
            radius: 8.0.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

pub fn toggle_pill_style(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme: &Theme, status: button::Status| {
        let st = current();
        let bg = if active {
            Color {
                a: 0.22,
                ..st.accent
            }
        } else if status == button::Status::Hovered {
            st.bg_surface_hover
        } else {
            st.bg_surface
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: if active {
                st.accent_light
            } else if status == button::Status::Hovered {
                TEXT_PRIMARY
            } else {
                TEXT_SECONDARY
            },
            border: Border {
                color: st.hairline,
                width: if st.card_style == CardStyle::Bordered {
                    0.7
                } else {
                    0.0
                },
                radius: rad(10.0, &st).into(),
            },
            ..Default::default()
        }
    }
}

pub fn media_card_button_style(_theme: &Theme, status: button::Status) -> button::Style {
    let st = current();
    let bg = match status {
        button::Status::Hovered => st.bg_surface_hover,
        button::Status::Pressed => Color::from_rgba(1.0, 0.96, 0.90, 0.12),
        _ => Color::TRANSPARENT,
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: TEXT_PRIMARY,
        border: Border {
            color: st.hairline,
            width: if st.card_style == CardStyle::Bordered {
                0.65
            } else {
                0.0
            },
            radius: rad(14.0, &st).into(),
        },
        ..Default::default()
    }
}

pub fn row_button_style(playing: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme: &Theme, status: button::Status| {
        let st = current();
        let bg = if playing {
            Color {
                a: 0.14,
                ..st.accent
            }
        } else if status == button::Status::Hovered {
            st.bg_surface_hover
        } else {
            Color::TRANSPARENT
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: if playing {
                st.accent_light
            } else {
                TEXT_PRIMARY
            },
            border: Border {
                radius: rad(10.0, &st).into(),
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

pub fn search_input_style(_theme: &Theme, status: text_input::Status) -> text_input::Style {
    let st = current();
    let border_color = match status {
        text_input::Status::Focused { .. } => Color {
            a: 0.55,
            ..st.accent
        },
        _ => Color::TRANSPARENT,
    };
    text_input::Style {
        background: Background::Color(st.bg_input),
        border: Border {
            color: border_color,
            width: 1.0,
            radius: rad(10.0, &st).into(),
        },
        icon: TEXT_SECONDARY,
        placeholder: TEXT_MUTED,
        value: TEXT_PRIMARY,
        selection: Color {
            a: 0.35,
            ..st.accent
        },
    }
}

pub fn search_inner_input_style(_theme: &Theme, _status: text_input::Status) -> text_input::Style {
    let st = current();
    text_input::Style {
        background: Background::Color(Color::TRANSPARENT),
        border: Border::default(),
        icon: TEXT_SECONDARY,
        placeholder: TEXT_MUTED,
        value: TEXT_PRIMARY,
        selection: Color {
            a: 0.35,
            ..st.accent
        },
    }
}

pub fn editor_style(
    _theme: &Theme,
    _status: iced::widget::text_editor::Status,
) -> iced::widget::text_editor::Style {
    let st = current();
    iced::widget::text_editor::Style {
        background: Background::Color(Color {
            a: 0.85,
            ..st.bg_drawer
        }),
        border: Border {
            color: st.hairline,
            width: 0.75,
            radius: rad(12.0, &st).into(),
        },
        placeholder: TEXT_MUTED,
        value: TEXT_PRIMARY,
        selection: Color {
            a: 0.35,
            ..st.accent
        },
    }
}

pub fn amber_slider_style(_theme: &Theme, status: slider::Status) -> slider::Style {
    let st = current();
    let handle_color = match status {
        slider::Status::Hovered | slider::Status::Dragged => st.accent_light,
        _ => TEXT_PRIMARY,
    };
    slider::Style {
        rail: slider::Rail {
            backgrounds: (
                Background::Color(st.accent),
                Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.14)),
            ),
            width: 3.5,
            border: Border {
                radius: 4.0.into(),
                ..Default::default()
            },
        },
        handle: slider::Handle {
            shape: slider::HandleShape::Circle { radius: 6.0 },
            background: Background::Color(handle_color),
            border_width: 0.0,
            border_color: Color::TRANSPARENT,
        },
    }
}

pub fn clean_scrollable_style(_theme: &Theme, status: scrollable::Status) -> scrollable::Style {
    let st = current();
    let scroller_color = match status {
        scrollable::Status::Hovered { .. } | scrollable::Status::Dragged { .. } => Color {
            a: 0.50,
            ..st.accent
        },
        _ => Color::from_rgba(0.95, 0.92, 0.88, 0.18),
    };
    scrollable::Style {
        container: container::Style::default(),
        vertical_rail: scrollable::Rail {
            background: None,
            border: Border::default(),
            scroller: scrollable::Scroller {
                background: Background::Color(scroller_color),
                border: Border {
                    radius: 4.0.into(),
                    ..Default::default()
                },
            },
        },
        horizontal_rail: scrollable::Rail {
            background: None,
            border: Border::default(),
            scroller: scrollable::Scroller {
                background: Background::Color(scroller_color),
                border: Border {
                    radius: 4.0.into(),
                    ..Default::default()
                },
            },
        },
        gap: None,
        auto_scroll: scrollable::AutoScroll {
            background: Background::Color(st.bg_player),
            border: Border::default(),
            shadow: Shadow::default(),
            icon: TEXT_PRIMARY,
        },
    }
}
