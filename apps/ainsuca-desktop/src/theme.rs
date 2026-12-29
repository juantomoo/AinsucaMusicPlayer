use iced::widget::{button, container, scrollable, slider, text_input};
use iced::{Background, Border, Color, Shadow, Theme, Vector};

// Paleta "Ainsuca Obsidian Glass" — alto contraste (>14:1 texto primario) con acento ámbar solar.
pub const BG_CANVAS: Color = Color::from_rgb(0.039, 0.047, 0.063); // #0A0C10
pub const BG_SIDEBAR: Color = Color::from_rgb(0.063, 0.075, 0.102); // #10131A
pub const BG_PLAYER: Color = Color::from_rgb(0.071, 0.086, 0.114); // #12161D
pub const BG_CARD: Color = Color::from_rgb(0.086, 0.106, 0.141); // #161B24
pub const BG_CARD_HOVER: Color = Color::from_rgb(0.118, 0.145, 0.192); // #1E2531
pub const BG_INPUT: Color = Color::from_rgb(0.055, 0.067, 0.090); // #0E1117

pub const BORDER_SUBTLE: Color = Color::from_rgb(0.145, 0.180, 0.239); // #252E3D
pub const BORDER_ACTIVE: Color = Color::from_rgb(0.910, 0.659, 0.286); // #E8A849

pub const TEXT_PRIMARY: Color = Color::from_rgb(0.949, 0.957, 0.973); // #F2F4F8
pub const TEXT_SECONDARY: Color = Color::from_rgb(0.553, 0.592, 0.659); // #8D97A8
pub const TEXT_MUTED: Color = Color::from_rgb(0.388, 0.431, 0.502); // #636E80

pub const ACCENT_GOLD: Color = Color::from_rgb(0.910, 0.659, 0.286); // #E8A849
pub const ACCENT_GOLD_LIGHT: Color = Color::from_rgb(0.965, 0.773, 0.420); // #F6C56B
pub const ACCENT_TEAL: Color = Color::from_rgb(0.224, 0.773, 0.663); // #39C5A9
pub const ACCENT_DANGER: Color = Color::from_rgb(0.898, 0.365, 0.365); // #E55D5D

pub fn app_theme() -> Theme {
    Theme::custom(
        "Ainsuca Obsidian".to_string(),
        iced::theme::Palette {
            background: BG_CANVAS,
            text: TEXT_PRIMARY,
            primary: ACCENT_GOLD,
            success: ACCENT_TEAL,
            warning: ACCENT_GOLD_LIGHT,
            danger: ACCENT_DANGER,
        },
    )
}

pub fn sidebar_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(BG_SIDEBAR)),
        border: Border {
            color: BORDER_SUBTLE,
            width: 1.0,
            radius: 0.0.into(),
        },
        ..Default::default()
    }
}

pub fn player_bar_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(BG_PLAYER)),
        border: Border {
            color: BORDER_SUBTLE,
            width: 1.0,
            radius: 0.0.into(),
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.45),
            offset: Vector::new(0.0, -4.0),
            blur_radius: 16.0,
        },
        ..Default::default()
    }
}

pub fn card_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(BG_CARD)),
        border: Border {
            color: BORDER_SUBTLE,
            width: 1.0,
            radius: 12.0.into(),
        },
        ..Default::default()
    }
}

pub fn pill_style(color: Color) -> impl Fn(&Theme) -> container::Style {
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

pub fn nav_button_style(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme: &Theme, status: button::Status| {
        let bg = if active {
            Color {
                a: 0.16,
                ..ACCENT_GOLD
            }
        } else {
            match status {
                button::Status::Hovered => BG_CARD_HOVER,
                button::Status::Pressed => BG_CARD,
                _ => Color::TRANSPARENT,
            }
        };
        let fg = if active {
            ACCENT_GOLD_LIGHT
        } else if status == button::Status::Hovered {
            TEXT_PRIMARY
        } else {
            TEXT_SECONDARY
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: fg,
            border: Border {
                color: if active {
                    Color {
                        a: 0.35,
                        ..ACCENT_GOLD
                    }
                } else {
                    Color::TRANSPARENT
                },
                width: 1.0,
                radius: 10.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn primary_button_style(_theme: &Theme, status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Hovered => ACCENT_GOLD_LIGHT,
        button::Status::Pressed => Color::from_rgb(0.80, 0.55, 0.20),
        button::Status::Disabled => Color::from_rgb(0.25, 0.25, 0.28),
        _ => ACCENT_GOLD,
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: Color::from_rgb(0.06, 0.05, 0.03),
        border: Border {
            radius: 999.0.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

pub fn ghost_button_style(_theme: &Theme, status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Hovered => BG_CARD_HOVER,
        button::Status::Pressed => BG_CARD,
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
            radius: 8.0.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

pub fn active_toggle_button_style(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme: &Theme, status: button::Status| {
        let bg = if active {
            Color {
                a: 0.18,
                ..ACCENT_TEAL
            }
        } else if status == button::Status::Hovered {
            BG_CARD_HOVER
        } else {
            BG_CARD
        };
        let fg = if active {
            ACCENT_TEAL
        } else if status == button::Status::Hovered {
            TEXT_PRIMARY
        } else {
            TEXT_SECONDARY
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: fg,
            border: Border {
                color: if active {
                    Color {
                        a: 0.45,
                        ..ACCENT_TEAL
                    }
                } else {
                    BORDER_SUBTLE
                },
                width: 1.0,
                radius: 8.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn card_button_style(_theme: &Theme, status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Hovered => BG_CARD_HOVER,
        button::Status::Pressed => BG_PLAYER,
        _ => BG_CARD,
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: TEXT_PRIMARY,
        border: Border {
            color: if status == button::Status::Hovered {
                Color {
                    a: 0.55,
                    ..ACCENT_GOLD
                }
            } else {
                BORDER_SUBTLE
            },
            width: 1.0,
            radius: 12.0.into(),
        },
        ..Default::default()
    }
}

pub fn row_button_style(playing: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme: &Theme, status: button::Status| {
        let bg = if playing {
            Color {
                a: 0.12,
                ..ACCENT_GOLD
            }
        } else if status == button::Status::Hovered {
            BG_CARD_HOVER
        } else {
            Color::TRANSPARENT
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: if playing {
                ACCENT_GOLD_LIGHT
            } else {
                TEXT_PRIMARY
            },
            border: Border {
                color: if playing {
                    Color {
                        a: 0.30,
                        ..ACCENT_GOLD
                    }
                } else {
                    Color::TRANSPARENT
                },
                width: 1.0,
                radius: 8.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn search_input_style(_theme: &Theme, status: text_input::Status) -> text_input::Style {
    let border_color = match status {
        text_input::Status::Focused { .. } => BORDER_ACTIVE,
        text_input::Status::Hovered => Color::from_rgb(0.28, 0.33, 0.42),
        _ => BORDER_SUBTLE,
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
            ..ACCENT_GOLD
        },
    }
}

pub fn gold_slider_style(_theme: &Theme, status: slider::Status) -> slider::Style {
    let handle_color = match status {
        slider::Status::Hovered | slider::Status::Dragged => ACCENT_GOLD_LIGHT,
        _ => TEXT_PRIMARY,
    };
    slider::Style {
        rail: slider::Rail {
            backgrounds: (
                Background::Color(ACCENT_GOLD),
                Background::Color(BORDER_SUBTLE),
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
            border_color: BG_CANVAS,
        },
    }
}

pub fn clean_scrollable_style(_theme: &Theme, status: scrollable::Status) -> scrollable::Style {
    let scroller_color = match status {
        scrollable::Status::Hovered { .. } | scrollable::Status::Dragged { .. } => {
            Color::from_rgba(0.55, 0.59, 0.66, 0.55)
        }
        _ => Color::from_rgba(0.45, 0.49, 0.56, 0.25),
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
            background: Background::Color(BG_CARD),
            border: Border::default(),
            shadow: Shadow::default(),
            icon: TEXT_PRIMARY,
        },
    }
}
