use ainsuca_library::Moodbar;
use iced::mouse;
use iced::widget::canvas::{self, Frame, Geometry, Path, Program, Stroke};
use iced::{Color, Point, Rectangle, Renderer, Size, Theme, Vector};

use crate::theme;

/// Emblema geométrico de Ainsuca ("el canto del ave" en lengua muisca).
#[derive(Debug, Clone, Copy, Default)]
pub struct AinsucaLogo;

impl<Message> Program<Message> for AinsucaLogo {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let h = bounds.height;

        // Fondo redondeado sutil
        let bg = Path::rounded_rectangle(
            Point::ORIGIN,
            Size::new(w, h),
            (w * 0.24).into(),
        );
        frame.fill(&bg, theme::BG_CARD);
        frame.stroke(
            &bg,
            Stroke::default()
                .with_color(theme::BORDER_SUBTLE)
                .with_width(1.2),
        );

        // Ala / trazo melódico superior en ámbar
        let wing = Path::new(|b| {
            b.move_to(Point::new(w * 0.19, h * 0.59));
            b.bezier_curve_to(
                Point::new(w * 0.28, h * 0.30),
                Point::new(w * 0.50, h * 0.19),
                Point::new(w * 0.78, h * 0.24),
            );
            b.bezier_curve_to(
                Point::new(w * 0.60, h * 0.34),
                Point::new(w * 0.50, h * 0.45),
                Point::new(w * 0.44, h * 0.62),
            );
            b.bezier_curve_to(
                Point::new(w * 0.37, h * 0.51),
                Point::new(w * 0.29, h * 0.49),
                Point::new(w * 0.19, h * 0.59),
            );
            b.close();
        });
        frame.fill(&wing, theme::ACCENT_GOLD);

        // Onda acústica inferior en turquesa
        let wave = Path::new(|b| {
            b.move_to(Point::new(w * 0.28, h * 0.69));
            b.bezier_curve_to(
                Point::new(w * 0.42, h * 0.56),
                Point::new(w * 0.59, h * 0.53),
                Point::new(w * 0.82, h * 0.58),
            );
            b.bezier_curve_to(
                Point::new(w * 0.67, h * 0.67),
                Point::new(w * 0.52, h * 0.76),
                Point::new(w * 0.36, h * 0.80),
            );
            b.bezier_curve_to(
                Point::new(w * 0.40, h * 0.74),
                Point::new(w * 0.36, h * 0.69),
                Point::new(w * 0.28, h * 0.69),
            );
            b.close();
        });
        frame.fill(&wave, theme::ACCENT_TEAL);

        // Ojo / nota focal
        frame.fill(
            &Path::circle(Point::new(w * 0.69, h * 0.37), w * 0.036),
            theme::TEXT_PRIMARY,
        );

        vec![frame.into_geometry()]
    }
}

/// Barra de progreso cromática interactiva basada en archivos `.mood` (Moodbar 24-bit).
/// Soporta clic y arrastre para buscar posición exacta en la pista.
pub struct MoodbarSeekBar<'a, Message> {
    pub mood: Option<&'a Moodbar>,
    pub progress: f32,
    pub on_seek: Box<dyn Fn(f32) -> Message + 'a>,
}

#[derive(Default)]
pub struct SeekBarState {
    dragging: bool,
}

impl<'a, Message> Program<Message> for MoodbarSeekBar<'a, Message> {
    type State = SeekBarState;

    fn update(
        &self,
        state: &mut Self::State,
        event: &canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        match event {
            canvas::Event::Mouse(mouse_event) => match mouse_event {
                mouse::Event::ButtonPressed(mouse::Button::Left) => {
                    if let Some(pos) = cursor.position_in(bounds) {
                        state.dragging = true;
                        let ratio = (pos.x / bounds.width.max(1.0)).clamp(0.0, 1.0);
                        return Some(canvas::Action::publish((self.on_seek)(ratio)).and_capture());
                    }
                }
                mouse::Event::CursorMoved { .. } if state.dragging => {
                    if let Some(pos) = cursor.position() {
                        let ratio = ((pos.x - bounds.x) / bounds.width.max(1.0)).clamp(0.0, 1.0);
                        return Some(canvas::Action::publish((self.on_seek)(ratio)).and_capture());
                    }
                }
                mouse::Event::ButtonReleased(mouse::Button::Left) if state.dragging => {
                    state.dragging = false;
                    return Some(canvas::Action::request_redraw());
                }
                _ => {}
            },
            _ => {}
        }
        None
    }

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let h = bounds.height;
        let bar_count = ((w / 4.0).floor() as usize).clamp(16, 220);
        let step = w / bar_count as f32;
        let bar_w = (step * 0.68).max(1.5);
        let progress = self.progress.clamp(0.0, 1.0);
        let cursor_x = w * progress;

        // Pista de fondo sutil
        let bg = Path::rounded_rectangle(
            Point::new(0.0, h * 0.36),
            Size::new(w, h * 0.28),
            (h * 0.14).into(),
        );
        frame.fill(&bg, Color::from_rgba(1.0, 1.0, 1.0, 0.04));

        if let Some(mood) = self.mood {
            let cols = mood.downsample(bar_count);
            for (i, [r, g, b]) in cols.into_iter().enumerate() {
                let x = i as f32 * step + (step - bar_w) * 0.5;
                let lum = (0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32) / 255.0;
                let bar_h = (h * (0.26 + lum * 0.68)).clamp(4.0, h - 2.0);
                let y = (h - bar_h) * 0.5;

                let played = x + bar_w * 0.5 <= cursor_x;
                let color = if played {
                    Color::from_rgb8(r.max(30), g.max(25), b.max(25))
                } else {
                    Color::from_rgba(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 0.32)
                };
                frame.fill(
                    &Path::rounded_rectangle(
                        Point::new(x, y),
                        Size::new(bar_w, bar_h),
                        (bar_w * 0.5).into(),
                    ),
                    color,
                );
            }
        } else {
            let track_h = 5.0;
            let y = (h - track_h) * 0.5;
            frame.fill(
                &Path::rounded_rectangle(Point::new(0.0, y), Size::new(w, track_h), 2.5.into()),
                theme::BORDER_SUBTLE,
            );
            if cursor_x > 1.0 {
                frame.fill(
                    &Path::rounded_rectangle(
                        Point::new(0.0, y),
                        Size::new(cursor_x, track_h),
                        2.5.into(),
                    ),
                    theme::ACCENT_GOLD,
                );
            }
        }

        // Guía de hover sutil
        if let Some(pos) = cursor.position_in(bounds) {
            frame.fill_rectangle(
                Point::new(pos.x, h * 0.08),
                Size::new(1.5, h * 0.84),
                Color::from_rgba(1.0, 1.0, 1.0, 0.35),
            );
        }

        // Playhead principal brillante
        frame.fill(
            &Path::rounded_rectangle(
                Point::new((cursor_x - 1.5).clamp(0.0, (w - 3.0).max(0.0)), 1.0),
                Size::new(3.0, (h - 2.0).max(4.0)),
                1.5.into(),
            ),
            theme::TEXT_PRIMARY,
        );
        // Pequeño halo ámbar en el centro del playhead
        frame.fill(
            &Path::circle(Point::new(cursor_x.clamp(2.0, (w - 2.0).max(2.0)), h * 0.5), 4.0),
            theme::ACCENT_GOLD_LIGHT,
        );

        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        state: &Self::State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if state.dragging {
            mouse::Interaction::Grabbing
        } else if cursor.is_over(bounds) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }
}

/// Portada placeholder minimalista cuando una pista o álbum no tiene imagen.
#[derive(Debug, Clone)]
pub struct PlaceholderCover {
    pub initials: String,
    pub seed: u64,
}

impl PlaceholderCover {
    pub fn from_label(label: &str) -> Self {
        let initials: String = label
            .split_whitespace()
            .filter_map(|w| w.chars().next())
            .take(2)
            .collect::<String>()
            .to_uppercase();
        let mut seed: u64 = 0xcbf2_9ce4_8422_2325;
        for b in label.as_bytes() {
            seed ^= *b as u64;
            seed = seed.wrapping_mul(0x0100_0000_01b3);
        }
        Self {
            initials: if initials.is_empty() { "♪".into() } else { initials },
            seed,
        }
    }
}

impl<Message> Program<Message> for PlaceholderCover {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let h = bounds.height;
        let r = ((self.seed & 0xFF) as f32 / 255.0) * 0.14 + 0.08;
        let g = (((self.seed >> 8) & 0xFF) as f32 / 255.0) * 0.14 + 0.10;
        let b = (((self.seed >> 16) & 0xFF) as f32 / 255.0) * 0.18 + 0.14;

        let rect = Path::rounded_rectangle(Point::ORIGIN, Size::new(w, h), 10.0.into());
        frame.fill(&rect, Color::from_rgb(r, g, b));

        let center = Point::new(w * 0.5, h * 0.5);
        frame.stroke(
            &Path::circle(center, w.min(h) * 0.34),
            Stroke::default()
                .with_color(Color::from_rgba(1.0, 1.0, 1.0, 0.08))
                .with_width(1.2),
        );
        frame.stroke(
            &Path::circle(center, w.min(h) * 0.18),
            Stroke::default()
                .with_color(Color::from_rgba(0.91, 0.66, 0.29, 0.22))
                .with_width(1.4),
        );

        let text = canvas::Text {
            content: self.initials.clone(),
            position: center - Vector::new(0.0, 1.0),
            color: Color::from_rgba(0.95, 0.96, 0.97, 0.72),
            size: (w.min(h) * 0.24).into(),
            align_x: iced::alignment::Horizontal::Center.into(),
            align_y: iced::alignment::Vertical::Center,
            ..Default::default()
        };
        frame.fill_text(text);
        vec![frame.into_geometry()]
    }
}
