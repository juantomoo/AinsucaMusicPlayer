use ainsuca_audio::{SPECTRUM_BARS, VisualizerFrame, WAVE_POINTS};
use ainsuca_library::Moodbar;
use iced::mouse;
use iced::widget::canvas::{self, Frame, Geometry, Path, Program, Stroke};
use iced::{Color, Point, Rectangle, Renderer, Size, Theme, Vector};

use crate::theme;

/// Emblema geométrico de Ainsuca ("el canto del ave" en lengua muisca):
/// silueta de loro cuyo plumaje y aro responden al color de acento elegido por el usuario.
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
        let accent = theme::accent();
        let accent_hi = theme::accent_light();
        let accent_deep = Color {
            r: accent.r * 0.62,
            g: accent.g * 0.62,
            b: accent.b * 0.62,
            a: 1.0,
        };
        let p = |x: f32, y: f32| Point::new(w * x / 128.0, h * y / 128.0);

        // Medallón Obsidian + aro dinámico con el color destacado
        let center = p(64.0, 64.0);
        frame.fill(&Path::circle(center, w * 0.48), Color::from_rgb(0.075, 0.066, 0.055));
        frame.stroke(
            &Path::circle(center, w * 0.455),
            Stroke::default()
                .with_color(Color { a: 0.78, ..accent })
                .with_width((w * 0.032).max(1.4)),
        );

        // Cola larga curva del loro (dentro del medallón con margen limpio)
        let tail = Path::new(|b| {
            b.move_to(p(45.0, 72.0));
            b.bezier_curve_to(p(39.0, 86.0), p(35.0, 96.0), p(34.0, 105.0));
            b.bezier_curve_to(p(42.0, 101.0), p(48.0, 93.0), p(55.0, 80.0));
            b.close();
        });
        frame.fill(&tail, accent_deep);

        let tail_inner = Path::new(|b| {
            b.move_to(p(51.0, 74.0));
            b.bezier_curve_to(p(46.0, 86.0), p(43.0, 96.0), p(43.0, 103.0));
            b.bezier_curve_to(p(50.0, 98.0), p(56.0, 89.0), p(61.0, 78.0));
            b.close();
        });
        frame.fill(&tail_inner, accent);

        // Cuerpo, cuello, cabeza y cresta continua (sin piezas separadas)
        let body = Path::new(|b| {
            b.move_to(p(52.0, 84.0));
            b.bezier_curve_to(p(39.0, 78.0), p(36.0, 58.0), p(43.0, 41.0));
            b.bezier_curve_to(p(47.0, 31.0), p(53.0, 26.0), p(60.0, 24.0));
            b.bezier_curve_to(p(55.0, 20.0), p(49.0, 19.0), p(44.0, 23.0));
            b.bezier_curve_to(p(52.0, 19.0), p(64.0, 19.0), p(73.0, 25.0));
            b.bezier_curve_to(p(79.0, 29.0), p(83.0, 35.0), p(83.0, 43.0));
            b.bezier_curve_to(p(82.0, 62.0), p(72.0, 81.0), p(52.0, 84.0));
            b.close();
        });
        frame.fill(&body, accent);

        // Ala plegada destacada en tono claro del acento
        let wing = Path::new(|b| {
            b.move_to(p(45.0, 64.0));
            b.bezier_curve_to(p(48.0, 50.0), p(60.0, 47.0), p(67.0, 56.0));
            b.bezier_curve_to(p(63.0, 71.0), p(53.0, 80.0), p(42.0, 85.0));
            b.bezier_curve_to(p(42.0, 77.0), p(43.0, 70.0), p(45.0, 64.0));
            b.close();
        });
        frame.fill(&wing, accent_hi);

        // Pico ganchudo superior característico de loro (unido al rostro)
        let upper_beak = Path::new(|b| {
            b.move_to(p(79.0, 33.0));
            b.bezier_curve_to(p(94.0, 32.0), p(102.0, 41.0), p(97.0, 58.0));
            b.bezier_curve_to(p(93.0, 50.0), p(87.0, 46.0), p(78.0, 47.0));
            b.close();
        });
        frame.fill(&upper_beak, theme::TEXT_PRIMARY);

        // Mandíbula inferior encajada bajo el pico superior
        let lower_beak = Path::new(|b| {
            b.move_to(p(79.0, 47.0));
            b.bezier_curve_to(p(86.0, 46.0), p(90.0, 49.0), p(88.0, 54.0));
            b.bezier_curve_to(p(84.0, 56.0), p(79.0, 54.0), p(77.0, 50.0));
            b.close();
        });
        frame.fill(&lower_beak, accent_deep);

        // Parche facial suave + ojo expresivo con brillo
        frame.fill(
            &Path::circle(p(69.5, 39.5), w * 0.068),
            Color { a: 0.92, ..theme::TEXT_PRIMARY },
        );
        frame.fill(
            &Path::circle(p(71.0, 39.3), w * 0.036),
            Color::from_rgb(0.06, 0.05, 0.04),
        );
        frame.fill(
            &Path::circle(p(72.5, 37.8), w * 0.013),
            theme::TEXT_PRIMARY,
        );

        vec![frame.into_geometry()]
    }
}

/// Fondo Obsidian Glass con halos radiales ultra suaves (sin banding visible).
#[derive(Debug, Clone, Copy, Default)]
pub struct ObsidianBackdrop;

impl<Message> Program<Message> for ObsidianBackdrop {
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

        let st = theme::current();
        frame.fill_rectangle(Point::ORIGIN, bounds.size(), st.bg_base);

        if st.halo_intensity <= 0.01 {
            return vec![frame.into_geometry()];
        }

        // 24 capas finas con caída cuadrática: difuminado suave con bajo costo de GPU.
        let amber_c = Point::new(w * 0.24, h * 0.12);
        let amber_r = w.max(h) * 0.56;
        let layers = 24usize;
        for step in (1..=layers).rev() {
            let t = step as f32 / layers as f32;
            let falloff = (1.0 - t) * (1.0 - t);
            let alpha = 0.0068 * st.halo_intensity * (0.35 + falloff * 1.45);
            frame.fill(
                &Path::circle(amber_c, amber_r * t),
                Color {
                    a: alpha,
                    ..st.halo_primary
                },
            );
        }

        let violet_c = Point::new(w * 0.84, h * 0.86);
        let violet_r = w.max(h) * 0.50;
        for step in (1..=20).rev() {
            let t = step as f32 / 20.0;
            let falloff = (1.0 - t) * (1.0 - t);
            let alpha = 0.0050 * st.halo_intensity * (0.30 + falloff * 1.40);
            frame.fill(
                &Path::circle(violet_c, violet_r * t),
                Color {
                    a: alpha,
                    ..st.halo_secondary
                },
            );
        }

        vec![frame.into_geometry()]
    }
}

/// Visualizador reactivo en tiempo real impulsado por `VisualizerFrame` (PCM real del motor Rust).
pub struct AudioVisualizer<'a> {
    pub frame_data: &'a VisualizerFrame,
    pub phase: f32,
    pub playing: bool,
}

impl<'a, Message> Program<Message> for AudioVisualizer<'a> {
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
        let center = Point::new(w * 0.5, h * 0.44);
        let peak = if self.playing {
            self.frame_data.peak
        } else {
            0.0
        };

        // Orbe armónico central que respira con la energía real de la pista.
        let base_r = w.min(h) * 0.22;
        let ring_r = base_r * (1.0 + peak * 0.34);
        let ac = theme::accent();
        for step in (1..=14).rev() {
            let t = step as f32 / 14.0;
            frame.fill(
                &Path::circle(center, ring_r * (0.7 + t * 0.9)),
                Color {
                    a: 0.011 * (1.1 - t * 0.85) * (0.4 + peak),
                    ..ac
                },
            );
        }

        // Anillo radial de espectro (32 bandas proyectadas en 64 barras simétricas).
        let radial_n = SPECTRUM_BARS * 2;
        for i in 0..radial_n {
            let bar_idx = if i < SPECTRUM_BARS {
                i
            } else {
                radial_n - 1 - i
            };
            let mag = if self.playing {
                self.frame_data.bars[bar_idx]
            } else {
                0.04
            };
            let angle = (i as f32 / radial_n as f32) * std::f32::consts::TAU
                - std::f32::consts::FRAC_PI_2
                + self.phase * 0.08;
            let inner = base_r * 0.92;
            let outer = inner + (w.min(h) * 0.03) + mag * (w.min(h) * 0.24);
            let p1 = Point::new(center.x + angle.cos() * inner, center.y + angle.sin() * inner);
            let p2 = Point::new(center.x + angle.cos() * outer, center.y + angle.sin() * outer);
            let mix = bar_idx as f32 / SPECTRUM_BARS as f32;
            let color = Color::from_rgba(
                ac.r * (1.0 - mix) + 0.204 * mix,
                ac.g * (1.0 - mix) + 0.827 * mix,
                ac.b * (1.0 - mix) + 0.600 * mix,
                0.45 + mag * 0.55,
            );
            frame.stroke(
                &Path::line(p1, p2),
                Stroke::default()
                    .with_color(color)
                    .with_width((w.min(h) * 0.009).clamp(2.0, 4.5)),
            );
        }

        // Espectro de barras limpio en la base.
        let bars_y_bottom = h * 0.90;
        let max_bar_h = h * 0.22;
        let bar_area_w = w * 0.78;
        let start_x = (w - bar_area_w) * 0.5;
        let step = bar_area_w / SPECTRUM_BARS as f32;
        let bar_w = (step * 0.62).max(2.5);
        for i in 0..SPECTRUM_BARS {
            let mag = if self.playing {
                self.frame_data.bars[i]
            } else {
                0.03
            };
            let bh = (mag * max_bar_h).max(3.0);
            let x = start_x + i as f32 * step + (step - bar_w) * 0.5;
            let mix = i as f32 / SPECTRUM_BARS as f32;
            let c = Color::from_rgba(
                ac.r * (1.0 - mix) + 0.204 * mix,
                ac.g * (1.0 - mix) + 0.827 * mix,
                ac.b * (1.0 - mix) + 0.600 * mix,
                0.40 + mag * 0.55,
            );
            frame.fill(
                &Path::rounded_rectangle(
                    Point::new(x, bars_y_bottom - bh),
                    Size::new(bar_w, bh),
                    (bar_w * 0.5).into(),
                ),
                c,
            );
        }

        // Osciloscopio fino superpuesto sobre el anillo.
        let wave_path = Path::new(|b| {
            let mid_y = center.y;
            let amp = base_r * 0.52;
            let wx0 = w * 0.14;
            let ww = w * 0.72;
            for i in 0..WAVE_POINTS {
                let s = if self.playing {
                    self.frame_data.wave[i]
                } else {
                    0.0
                };
                let x = wx0 + (i as f32 / (WAVE_POINTS - 1) as f32) * ww;
                let y = mid_y + s * amp;
                if i == 0 {
                    b.move_to(Point::new(x, y));
                } else {
                    b.line_to(Point::new(x, y));
                }
            }
        });
        frame.stroke(
            &wave_path,
            Stroke::default()
                .with_color(Color::from_rgba(0.969, 0.957, 0.937, 0.65))
                .with_width(1.6),
        );

        vec![frame.into_geometry()]
    }
}

/// Barra de progreso cromática interactiva basada en `.mood` (24-bit) o señal animada `EN VIVO`.
pub struct MoodbarSeekBar<'a, Message> {
    pub mood: Option<&'a Moodbar>,
    pub progress: f32,
    pub is_live: bool,
    pub pulse_phase: f32,
    pub playing: bool,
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
        if self.is_live {
            return None;
        }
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

        if self.is_live {
            let bars = ((w / 6.0).floor() as usize).clamp(16, 120);
            let step = w / bars as f32;
            let bar_w = (step * 0.55).max(2.0);
            for i in 0..bars {
                let norm = i as f32 / bars as f32;
                let wave = if self.playing {
                    ((norm * 14.0 + self.pulse_phase).sin() * 0.5 + 0.5)
                        * ((norm * 5.0 - self.pulse_phase * 0.6).cos() * 0.4 + 0.6)
                } else {
                    0.18
                };
                let bar_h = (h * (0.20 + wave * 0.72)).clamp(3.0, h - 2.0);
                let x = i as f32 * step + (step - bar_w) * 0.5;
                let y = (h - bar_h) * 0.5;
                let ac = theme::accent();
                let color = if i % 2 == 0 {
                    Color {
                        a: 0.35 + wave * 0.60,
                        ..ac
                    }
                } else {
                    Color::from_rgba(0.204, 0.827, 0.600, 0.30 + wave * 0.55)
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
            return vec![frame.into_geometry()];
        }

        let bar_count = ((w / 4.2).floor() as usize).clamp(18, 200);
        let step = w / bar_count as f32;
        let bar_w = (step * 0.66).max(1.5);
        let progress = self.progress.clamp(0.0, 1.0);
        let cursor_x = w * progress;

        if let Some(mood) = self.mood {
            let cols = mood.downsample(bar_count);
            for (i, [r, g, b]) in cols.into_iter().enumerate() {
                let x = i as f32 * step + (step - bar_w) * 0.5;
                let lum = (0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32) / 255.0;
                let bar_h = (h * (0.26 + lum * 0.68)).clamp(4.0, h - 2.0);
                let y = (h - bar_h) * 0.5;

                let played = x + bar_w * 0.5 <= cursor_x;
                let color = if played {
                    Color::from_rgb8(r.max(36), g.max(28), b.max(26))
                } else {
                    Color::from_rgba(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 0.28)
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
            let track_h = 4.5;
            let y = (h - track_h) * 0.5;
            frame.fill(
                &Path::rounded_rectangle(Point::new(0.0, y), Size::new(w, track_h), 2.25.into()),
                Color::from_rgba(1.0, 1.0, 1.0, 0.12),
            );
            if cursor_x > 1.0 {
                frame.fill(
                    &Path::rounded_rectangle(
                        Point::new(0.0, y),
                        Size::new(cursor_x, track_h),
                        2.25.into(),
                    ),
                    theme::accent(),
                );
            }
        }

        if let Some(pos) = cursor.position_in(bounds) {
            frame.fill_rectangle(
                Point::new(pos.x, h * 0.10),
                Size::new(1.5, h * 0.80),
                Color::from_rgba(1.0, 1.0, 1.0, 0.35),
            );
        }

        frame.fill(
            &Path::rounded_rectangle(
                Point::new((cursor_x - 1.5).clamp(0.0, (w - 3.0).max(0.0)), 1.5),
                Size::new(3.0, (h - 3.0).max(4.0)),
                1.5.into(),
            ),
            theme::TEXT_PRIMARY,
        );
        frame.fill(
            &Path::circle(Point::new(cursor_x.clamp(3.0, (w - 3.0).max(3.0)), h * 0.5), 4.0),
            theme::accent_light(),
        );

        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        state: &Self::State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if self.is_live {
            mouse::Interaction::default()
        } else if state.dragging {
            mouse::Interaction::Grabbing
        } else if cursor.is_over(bounds) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }
}

/// Portada artística generativa cuando una pista/emisora no tiene carátula.
#[derive(Debug, Clone)]
pub struct PlaceholderCover {
    pub initials: String,
    pub seed: u64,
    pub radius: f32,
}

impl PlaceholderCover {
    pub fn from_label(label: &str, radius: f32) -> Self {
        let initials: String = label
            .split_whitespace()
            .filter_map(|w| w.chars().find(|c| c.is_alphanumeric()))
            .take(2)
            .collect::<String>()
            .to_uppercase();
        let mut seed: u64 = 0xcbf2_9ce4_8422_2325;
        for b in label.as_bytes() {
            seed ^= *b as u64;
            seed = seed.wrapping_mul(0x0100_0000_01b3);
        }
        Self {
            initials: if initials.is_empty() { "A".into() } else { initials },
            seed,
            radius,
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
        let g = (((self.seed >> 8) & 0xFF) as f32 / 255.0) * 0.11 + 0.06;
        let b = (((self.seed >> 16) & 0xFF) as f32 / 255.0) * 0.14 + 0.06;

        let rect = Path::rounded_rectangle(Point::ORIGIN, Size::new(w, h), self.radius.into());
        frame.fill(&rect, Color::from_rgb(r, g, b));

        // Orbe luminoso estilo Obsidian Glass
        let orb_x = w * (0.28 + ((self.seed >> 24) & 0x3F) as f32 / 140.0);
        let orb_y = h * (0.28 + ((self.seed >> 32) & 0x3F) as f32 / 140.0);
        let orb_color = match self.seed % 3 {
            0 => (0.961, 0.620, 0.043),
            1 => (0.204, 0.827, 0.600),
            _ => (0.659, 0.333, 0.969),
        };
        for step in (1..=4).rev() {
            let t = step as f32 / 4.0;
            frame.fill(
                &Path::circle(Point::new(orb_x, orb_y), w.min(h) * 0.42 * t),
                Color::from_rgba(orb_color.0, orb_color.1, orb_color.2, 0.10 * (1.1 - t * 0.8)),
            );
        }

        let center = Point::new(w * 0.5, h * 0.5);
        frame.stroke(
            &Path::circle(center, w.min(h) * 0.30),
            Stroke::default()
                .with_color(Color::from_rgba(1.0, 1.0, 1.0, 0.12))
                .with_width(1.2),
        );

        let text = canvas::Text {
            content: self.initials.clone(),
            position: center - Vector::new(0.0, 1.0),
            color: Color::from_rgba(0.969, 0.957, 0.937, 0.84),
            size: (w.min(h) * 0.24).into(),
            align_x: iced::alignment::Horizontal::Center.into(),
            align_y: iced::alignment::Vertical::Center,
            ..Default::default()
        };
        frame.fill_text(text);
        vec![frame.into_geometry()]
    }
}
