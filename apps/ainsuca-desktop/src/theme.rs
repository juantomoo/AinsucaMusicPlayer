use iced::widget::{button, container, scrollable, slider, text_input};
use iced::{Background, Border, Color, Shadow, Theme, Vector};

// Paleta "Ainsuca Obsidian Glass" inspirada en EclipseTV Obsidian (cálido, editorial, AAA):
// Negro cálido #0A0907, vidrio ahumado #16130F, bordes blancos sutiles, ámbar solar #F59E0B y botón crema #F7F4EF.
pub const BG_OBSIDIAN: Color = Color::from_rgb(0.039, 0.035, 0.027); // #0A0907
pub const BG_DOCK: Color = Color::from_rgba(0.094, 0.082, 0.067, 0.88); // #181511 @ 88%
pub const BG_GLASS: Color = Color::from_rgba(0.098, 0.086, 0.071, 0.80); // #191612 @ 80%
pub const BG_CARD: Color = Color::from_rgba(0.118, 0.106, 0.090, 0.78); // #1E1B17 @ 78%
pub const BG_CARD_HOVER: Color = Color::from_rgba(1.0, 0.98, 0.94, 0.10);
pub const BG_INPUT: Color = Color::from_rgba(0.070, 0.063, 0.051, 0.86);

pub const BORDER_GLASS: Color = Color::from_rgba(1.0, 1.0, 1.0, 0.11);
pub const BORDER_GLASS_HOVER: Color = Color::from_rgba(1.0, 1.0, 1.0, 0.24);
pub const BORDER_AMBER: Color = Color::from_rgba(0.961, 0.620, 0.043, 0.55);

pub const TEXT_PRIMARY: Color = Color::from_rgb(0.969, 0.957, 0.937); // #F7F4EF
pub const TEXT_SECONDARY: Color = Color::from_rgba(0.949, 0.925, 0.886, 0.68); // #F2ECE2 @ 68%
pub const TEXT_MUTED: Color = Color::from_rgba(0.949, 0.925, 0.886, 0.44);

pub const ACCENT_AMBER: Color = Color::from_rgb(0.961, 0.620, 0.043); // #F59E0B
pub const ACCENT_AMBER_LIGHT: Color = Color::from_rgb(0.988, 0.804, 0.369); // #FCCD5E
pub const ACCENT_EMERALD: Color = Color::from_rgb(0.204, 0.827, 0.600); // #34D399
pub const ACCENT_CORAL: Color = Color::from_rgb(0.973, 0.443, 0.443); // #F87171
pub const ACCENT_VIOLET: Color = Color::from_rgb(0.659, 0.333, 0.969); // #A855F7

pub const INK_ON_LIGHT: Color = Color::from_rgb(0.055, 0.047, 0.035); // #0E0C09

pub fn app_theme() -> Theme {
    Theme::custom(
        "Ainsuca Obsidian Glass".to_string(),
        iced::theme::Palette {
            background: BG_OBSIDIAN,
            text: TEXT_PRIMARY,
            primary: ACCENT_AMBER,
            success: ACCENT_EMERALD,
            warning: ACCENT_AMBER_LIGHT,
            danger: ACCENT_CORAL,
        },
    )
}

/// Dock lateral izquierdo flotante en cápsula (inspirado en `#leftDock` de EclipseTV Obsidian).
pub fn floating_dock_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(BG_DOCK)),
        border: Border {
            color: BORDER_GLASS,
            width: 1.0,
            radius: 34.0.into(),
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.50),
            offset: Vector::new(0.0, 14.0),
            blur_radius: 34.0,
        },
        ..Default::default()
    }
}

/// Marco principal de vidrio ahumado que envuelve el área de contenido.
pub fn shell_panel_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgba(0.065, 0.057, 0.047, 0.68))),
        border: Border {
            color: BORDER_GLASS,
            width: 1.0,
            radius: 28.0.into(),
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.42),
            offset: Vector::new(0.0, 16.0),
            blur_radius: 36.0,
        },
        ..Default::default()
    }
}

/// Cápsula inferior flotante de reproducción.
pub fn floating_player_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgba(0.090, 0.078, 0.063, 0.90))),
        border: Border {
            color: BORDER_GLASS,
            width: 1.0,
            radius: 26.0.into(),
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.58),
            offset: Vector::new(0.0, 10.0),
            blur_radius: 28.0,
        },
        ..Default::default()
    }
}

/// Tarjeta Bento con borde sutil y esquinas amplias (`20px`).
pub fn bento_card_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(BG_CARD)),
        border: Border {
            color: BORDER_GLASS,
            width: 1.0,
            radius: 20.0.into(),
        },
        ..Default::default()
    }
}

/// Tarjeta Hero destacada con sutil tinte ámbar Obsidian.
pub fn hero_card_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgba(0.118, 0.094, 0.063, 0.88))),
        border: Border {
            color: Color::from_rgba(0.961, 0.620, 0.043, 0.28),
            width: 1.0,
            radius: 24.0.into(),
        },
        shadow: Shadow {
            color: Color::from_rgba(0.961, 0.620, 0.043, 0.08),
            offset: Vector::new(0.0, 8.0),
            blur_radius: 32.0,
        },
        ..Default::default()
    }
}

pub fn pill_container_style(color: Color) -> impl Fn(&Theme) -> container::Style {
    move |_theme: &Theme| container::Style {
        background: Some(Background::Color(Color { a: 0.14, ..color })),
        border: Border {
            color: Color { a: 0.40, ..color },
            width: 1.0,
            radius: 999.0.into(),
        },
        ..Default::default()
    }
}

pub fn glass_chip_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(BG_GLASS)),
        border: Border {
            color: BORDER_GLASS,
            width: 1.0,
            radius: 999.0.into(),
        },
        ..Default::default()
    }
}

/// Botón del dock vertical flotante (píldora con halo sutil cuando está activo).
pub fn dock_button_style(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme: &Theme, status: button::Status| {
        let bg = if active {
            Color::from_rgba(1.0, 0.96, 0.90, 0.14)
        } else {
            match status {
                button::Status::Hovered => Color::from_rgba(1.0, 1.0, 1.0, 0.07),
                button::Status::Pressed => Color::from_rgba(1.0, 1.0, 1.0, 0.11),
                _ => Color::TRANSPARENT,
            }
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: if active {
                TEXT_PRIMARY
            } else if status == button::Status::Hovered {
                TEXT_PRIMARY
            } else {
                TEXT_SECONDARY
            },
            border: Border {
                color: if active {
                    Color::from_rgba(0.961, 0.620, 0.043, 0.40)
                } else {
                    Color::TRANSPARENT
                },
                width: 1.0,
                radius: 20.0.into(),
            },
            ..Default::default()
        }
    }
}

/// Píldora de navegación/categoría superior (activa en blanco crema #F7F4EF, como EclipseTV).
pub fn filter_pill_style(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme: &Theme, status: button::Status| {
        let bg = if active {
            TEXT_PRIMARY
        } else {
            match status {
                button::Status::Hovered => Color::from_rgba(1.0, 1.0, 1.0, 0.14),
                button::Status::Pressed => Color::from_rgba(1.0, 1.0, 1.0, 0.18),
                _ => Color::from_rgba(1.0, 1.0, 1.0, 0.07),
            }
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: if active { INK_ON_LIGHT } else { TEXT_PRIMARY },
            border: Border {
                color: if active {
                    TEXT_PRIMARY
                } else {
                    BORDER_GLASS
                },
                width: 1.0,
                radius: 999.0.into(),
            },
            ..Default::default()
        }
    }
}

/// Botón primario editorial (blanco crema #F7F4EF sobre obsidiana, tinta oscura).
pub fn hero_cta_button_style(_theme: &Theme, status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Hovered => Color::from_rgb(1.0, 0.99, 0.97),
        button::Status::Pressed => Color::from_rgb(0.88, 0.85, 0.80),
        _ => TEXT_PRIMARY,
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: INK_ON_LIGHT,
        border: Border {
            radius: 999.0.into(),
            ..Default::default()
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.35),
            offset: Vector::new(0.0, 4.0),
            blur_radius: 14.0,
        },
        ..Default::default()
    }
}

/// Botón circular Play/Pause ámbar solar.
pub fn play_circle_style(_theme: &Theme, status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Hovered => ACCENT_AMBER_LIGHT,
        button::Status::Pressed => Color::from_rgb(0.82, 0.50, 0.03),
        _ => TEXT_PRIMARY,
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: INK_ON_LIGHT,
        border: Border {
            radius: 999.0.into(),
            ..Default::default()
        },
        shadow: Shadow {
            color: if status == button::Status::Hovered {
                Color::from_rgba(0.961, 0.620, 0.043, 0.45)
            } else {
                Color::from_rgba(0.0, 0.0, 0.0, 0.35)
            },
            offset: Vector::new(0.0, 2.0),
            blur_radius: 12.0,
        },
        ..Default::default()
    }
}

pub fn ghost_icon_button_style(_theme: &Theme, status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Hovered => Color::from_rgba(1.0, 1.0, 1.0, 0.10),
        button::Status::Pressed => Color::from_rgba(1.0, 1.0, 1.0, 0.16),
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
            radius: 999.0.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

pub fn toggle_pill_style(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme: &Theme, status: button::Status| {
        let bg = if active {
            Color::from_rgba(0.961, 0.620, 0.043, 0.18)
        } else if status == button::Status::Hovered {
            Color::from_rgba(1.0, 1.0, 1.0, 0.10)
        } else {
            Color::from_rgba(1.0, 1.0, 1.0, 0.04)
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: if active {
                ACCENT_AMBER_LIGHT
            } else if status == button::Status::Hovered {
                TEXT_PRIMARY
            } else {
                TEXT_SECONDARY
            },
            border: Border {
                color: if active { BORDER_AMBER } else { BORDER_GLASS },
                width: 1.0,
                radius: 999.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn media_card_button_style(_theme: &Theme, status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Hovered => Color::from_rgba(1.0, 0.96, 0.90, 0.09),
        button::Status::Pressed => Color::from_rgba(1.0, 0.96, 0.90, 0.13),
        _ => Color::from_rgba(0.118, 0.106, 0.090, 0.72),
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: TEXT_PRIMARY,
        border: Border {
            color: if status == button::Status::Hovered {
                BORDER_GLASS_HOVER
            } else {
                BORDER_GLASS
            },
            width: 1.0,
            radius: 18.0.into(),
        },
        shadow: if status == button::Status::Hovered {
            Shadow {
                color: Color::from_rgba(0.961, 0.620, 0.043, 0.14),
                offset: Vector::new(0.0, 6.0),
                blur_radius: 18.0,
            }
        } else {
            Shadow::default()
        },
        ..Default::default()
    }
}

pub fn row_button_style(playing: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme: &Theme, status: button::Status| {
        let bg = if playing {
            Color::from_rgba(0.961, 0.620, 0.043, 0.13)
        } else if status == button::Status::Hovered {
            BG_CARD_HOVER
        } else {
            Color::TRANSPARENT
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: if playing {
                ACCENT_AMBER_LIGHT
            } else {
                TEXT_PRIMARY
            },
            border: Border {
                color: if playing {
                    BORDER_AMBER
                } else {
                    Color::TRANSPARENT
                },
                width: 1.0,
                radius: 12.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn search_input_style(_theme: &Theme, status: text_input::Status) -> text_input::Style {
    let border_color = match status {
        text_input::Status::Focused { .. } => BORDER_AMBER,
        text_input::Status::Hovered => BORDER_GLASS_HOVER,
        _ => BORDER_GLASS,
    };
    text_input::Style {
        background: Background::Color(BG_INPUT),
        border: Border {
            color: border_color,
            width: 1.0,
            radius: 999.0.into(),
        },
        icon: TEXT_SECONDARY,
        placeholder: TEXT_MUTED,
        value: TEXT_PRIMARY,
        selection: Color {
            a: 0.35,
            ..ACCENT_AMBER
        },
    }
}

pub fn search_inner_input_style(_theme: &Theme, _status: text_input::Status) -> text_input::Style {
    text_input::Style {
        background: Background::Color(Color::TRANSPARENT),
        border: Border::default(),
        icon: TEXT_SECONDARY,
        placeholder: TEXT_MUTED,
        value: TEXT_PRIMARY,
        selection: Color {
            a: 0.35,
            ..ACCENT_AMBER
        },
    }
}

pub fn amber_slider_style(_theme: &Theme, status: slider::Status) -> slider::Style {
    let handle_color = match status {
        slider::Status::Hovered | slider::Status::Dragged => ACCENT_AMBER_LIGHT,
        _ => TEXT_PRIMARY,
    };
    slider::Style {
        rail: slider::Rail {
            backgrounds: (
                Background::Color(ACCENT_AMBER),
                Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.14)),
            ),
            width: 4.0,
            border: Border {
                radius: 4.0.into(),
                ..Default::default()
            },
        },
        handle: slider::Handle {
            shape: slider::HandleShape::Circle { radius: 6.5 },
            background: Background::Color(handle_color),
            border_width: 1.0,
            border_color: BG_OBSIDIAN,
        },
    }
}

pub fn clean_scrollable_style(_theme: &Theme, status: scrollable::Status) -> scrollable::Style {
    let scroller_color = match status {
        scrollable::Status::Hovered { .. } | scrollable::Status::Dragged { .. } => {
            Color::from_rgba(0.961, 0.620, 0.043, 0.55)
        }
        _ => Color::from_rgba(0.95, 0.92, 0.88, 0.22),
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
            background: Background::Color(BG_DOCK),
            border: Border::default(),
            shadow: Shadow::default(),
            icon: TEXT_PRIMARY,
        },
    }
}
