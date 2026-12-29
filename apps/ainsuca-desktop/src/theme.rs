use iced::widget::{button, container, scrollable, slider, text_input};
use iced::{Background, Border, Color, Shadow, Theme, Vector};

// Sistema editorial "Ainsuca Obsidian" — sin cajas ni cápsulas recargadas:
// Elevación tonal sutil, espacio generoso, texto de alto contraste y acento ámbar cálido.
pub const BG_OBSIDIAN: Color = Color::from_rgb(0.039, 0.035, 0.027); // #0A0907
pub const BG_DOCK: Color = Color::from_rgba(0.075, 0.067, 0.055, 0.72);
pub const BG_SURFACE: Color = Color::from_rgba(1.0, 0.96, 0.90, 0.045);
pub const BG_SURFACE_HOVER: Color = Color::from_rgba(1.0, 0.96, 0.90, 0.085);
pub const BG_PLAYER: Color = Color::from_rgba(0.055, 0.048, 0.040, 0.86);
pub const BG_INPUT: Color = Color::from_rgba(1.0, 0.96, 0.90, 0.06);

pub const HAIRLINE: Color = Color::from_rgba(1.0, 1.0, 1.0, 0.065);
pub const BORDER_AMBER: Color = Color::from_rgba(0.961, 0.620, 0.043, 0.45);

pub const TEXT_PRIMARY: Color = Color::from_rgb(0.969, 0.957, 0.937); // #F7F4EF
pub const TEXT_SECONDARY: Color = Color::from_rgba(0.949, 0.925, 0.886, 0.68);
pub const TEXT_MUTED: Color = Color::from_rgba(0.949, 0.925, 0.886, 0.40);

pub const ACCENT_AMBER: Color = Color::from_rgb(0.961, 0.620, 0.043); // #F59E0B
pub const ACCENT_AMBER_LIGHT: Color = Color::from_rgb(0.988, 0.804, 0.369); // #FCCD5E
pub const ACCENT_EMERALD: Color = Color::from_rgb(0.204, 0.827, 0.600); // #34D399
pub const ACCENT_CORAL: Color = Color::from_rgb(0.973, 0.443, 0.443); // #F87171
pub const ACCENT_VIOLET: Color = Color::from_rgb(0.659, 0.333, 0.969); // #A855F7

pub const INK_ON_LIGHT: Color = Color::from_rgb(0.055, 0.047, 0.035);

pub fn app_theme() -> Theme {
    Theme::custom(
        "Ainsuca Obsidian".to_string(),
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

/// Dock lateral sutil sin borde marcado.
pub fn floating_dock_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(BG_DOCK)),
        border: Border {
            color: HAIRLINE,
            width: 0.75,
            radius: 24.0.into(),
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.32),
            offset: Vector::new(0.0, 10.0),
            blur_radius: 28.0,
        },
        ..Default::default()
    }
}

/// Contenedor principal abierto (cero marco exterior tipo caja).
pub fn shell_panel_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::TRANSPARENT)),
        border: Border::default(),
        ..Default::default()
    }
}

/// Barra inferior translúcida limpia sin borde grueso.
pub fn floating_player_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(BG_PLAYER)),
        border: Border {
            color: HAIRLINE,
            width: 0.75,
            radius: 18.0.into(),
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.45),
            offset: Vector::new(0.0, 6.0),
            blur_radius: 24.0,
        },
        ..Default::default()
    }
}

/// Superficie tonal sin borde (reemplaza las cajas encapsuladas).
pub fn bento_card_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(BG_SURFACE)),
        border: Border {
            radius: 16.0.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

/// Panel de información desplegable translúcido y sobrio.
pub fn info_drawer_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgba(0.06, 0.052, 0.044, 0.62))),
        border: Border {
            color: HAIRLINE,
            width: 0.75,
            radius: 18.0.into(),
        },
        ..Default::default()
    }
}

/// Zona Hero limpia con tinte cálido casi imperceptible y cero borde.
pub fn hero_card_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgba(0.14, 0.11, 0.07, 0.50))),
        border: Border {
            radius: 20.0.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

/// Etiqueta de texto minimalista (sin borde tipo cápsula dura).
pub fn pill_container_style(color: Color) -> impl Fn(&Theme) -> container::Style {
    move |_theme: &Theme| container::Style {
        background: Some(Background::Color(Color { a: 0.13, ..color })),
        border: Border {
            radius: 6.0.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

pub fn glass_chip_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(BG_INPUT)),
        border: Border {
            radius: 12.0.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

/// Botón del dock vertical minimalista.
pub fn dock_button_style(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme: &Theme, status: button::Status| {
        let bg = if active {
            Color::from_rgba(1.0, 0.96, 0.90, 0.11)
        } else {
            match status {
                button::Status::Hovered => Color::from_rgba(1.0, 1.0, 1.0, 0.06),
                button::Status::Pressed => Color::from_rgba(1.0, 1.0, 1.0, 0.10),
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
                radius: 14.0.into(),
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

/// Selector superior tipo tab limpio (sin cápsulas con bordes).
pub fn filter_pill_style(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme: &Theme, status: button::Status| {
        let bg = if active {
            TEXT_PRIMARY
        } else {
            match status {
                button::Status::Hovered => BG_SURFACE_HOVER,
                button::Status::Pressed => Color::from_rgba(1.0, 1.0, 1.0, 0.12),
                _ => Color::TRANSPARENT,
            }
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: if active { INK_ON_LIGHT } else { TEXT_SECONDARY },
            border: Border {
                radius: 10.0.into(),
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

/// Botón de acción principal crema limpio.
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
            radius: 12.0.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

pub fn play_circle_style(_theme: &Theme, status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Hovered => ACCENT_AMBER_LIGHT,
        button::Status::Pressed => Color::from_rgb(0.84, 0.52, 0.03),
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
    let bg = match status {
        button::Status::Hovered => BG_SURFACE_HOVER,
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
            radius: 10.0.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

/// Línea de letra interactiva — 100% abierta y tipográfica, sin caja ni cápsula.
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
        let bg = if active {
            Color::from_rgba(0.961, 0.620, 0.043, 0.20)
        } else if status == button::Status::Hovered {
            BG_SURFACE_HOVER
        } else {
            BG_SURFACE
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
                radius: 10.0.into(),
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

/// Tarjeta de álbum/radio/streaming sin borde recargado: se siente limpia y flotante.
pub fn media_card_button_style(_theme: &Theme, status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Hovered => BG_SURFACE_HOVER,
        button::Status::Pressed => Color::from_rgba(1.0, 0.96, 0.90, 0.12),
        _ => Color::TRANSPARENT,
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: TEXT_PRIMARY,
        border: Border {
            radius: 14.0.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

/// Fila de lista minimalista (solo tinte suave al reproducir o pasar el ratón).
pub fn row_button_style(playing: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme: &Theme, status: button::Status| {
        let bg = if playing {
            Color::from_rgba(0.961, 0.620, 0.043, 0.11)
        } else if status == button::Status::Hovered {
            BG_SURFACE_HOVER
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
                radius: 10.0.into(),
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

pub fn search_input_style(_theme: &Theme, status: text_input::Status) -> text_input::Style {
    let border_color = match status {
        text_input::Status::Focused { .. } => BORDER_AMBER,
        _ => Color::TRANSPARENT,
    };
    text_input::Style {
        background: Background::Color(BG_INPUT),
        border: Border {
            color: border_color,
            width: 1.0,
            radius: 10.0.into(),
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

pub fn editor_style(_theme: &Theme, _status: iced::widget::text_editor::Status) -> iced::widget::text_editor::Style {
    iced::widget::text_editor::Style {
        background: Background::Color(Color::from_rgba(0.05, 0.044, 0.036, 0.72)),
        border: Border {
            color: HAIRLINE,
            width: 0.75,
            radius: 12.0.into(),
        },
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
    let scroller_color = match status {
        scrollable::Status::Hovered { .. } | scrollable::Status::Dragged { .. } => {
            Color::from_rgba(0.961, 0.620, 0.043, 0.45)
        }
        _ => Color::from_rgba(0.95, 0.92, 0.88, 0.16),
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
            background: Background::Color(BG_PLAYER),
            border: Border::default(),
            shadow: Shadow::default(),
            icon: TEXT_PRIMARY,
        },
    }
}
