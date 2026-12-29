use ainsuca_online::LyricCue;

/// Métricas compartidas entre el renderizado de letras y el cálculo de auto-scroll.
pub const LYRICS_SPACING: f32 = 14.0;
pub const LYRICS_PAD_V: f32 = 4.0;
pub const LYRICS_PAD_H: f32 = 10.0;
pub const LYRICS_LINE_HEIGHT_REL: f32 = 1.3;
pub const LYRICS_ACTIVE_TS_RESERVE: f32 = 48.0; // timestamp + spacing en línea activa

/// Ancho aproximado (en múltiplos de `font_size`) por carácter en fuentes sans proporcionales
/// (Fira Sans / Noto Sans / Inter).
fn char_width_em(ch: char) -> f32 {
    match ch {
        ' ' | '\t' => 0.27,
        'i' | 'l' | 'j' | 'I' | '!' | '.' | ',' | ':' | ';' | '\'' | '|' | '`' => 0.28,
        'f' | 'r' | 't' | '(' | ')' | '[' | ']' | '-' | '/' | '\\' => 0.38,
        'm' | 'w' | 'M' | 'W' | 'Ñ' => 0.80,
        'O' | 'Q' | 'G' | 'D' | 'H' | 'N' | 'U' | 'B' | 'R' | 'C' => 0.66,
        'A'..='Z' | 'Á' | 'É' | 'Í' | 'Ó' | 'Ú' => 0.60,
        '0'..='9' => 0.55,
        c if c >= '\u{2E80}' => 1.05,
        _ => 0.50,
    }
}

fn measure_word_px(word: &str, font_size: f32) -> f32 {
    word.chars().map(char_width_em).sum::<f32>() * font_size * 1.03
}

/// Simula word-wrapping real (igual que el layout de texto de Iced) y devuelve cuántas líneas ocupa.
pub fn estimate_wrapped_lines(text: &str, font_size: f32, max_width_px: f32) -> usize {
    let available = max_width_px.max(font_size * 4.0);
    let space_w = 0.27 * font_size * 1.03;
    let mut total_lines = 0usize;

    for paragraph in text.split('\n') {
        let mut line_w = 0.0_f32;
        let mut lines = 1usize;
        for word in paragraph.split_whitespace() {
            let ww = measure_word_px(word, font_size);
            if line_w <= 0.01 {
                if ww > available {
                    lines += ((ww / available).ceil() as usize).saturating_sub(1);
                    line_w = ww % available;
                } else {
                    line_w = ww;
                }
            } else if line_w + space_w + ww <= available {
                line_w += space_w + ww;
            } else {
                lines += 1;
                if ww > available {
                    lines += ((ww / available).ceil() as usize).saturating_sub(1);
                    line_w = ww % available;
                } else {
                    line_w = ww;
                }
            }
        }
        total_lines += lines;
    }

    total_lines.max(1)
}

/// Tamaño de fuente exacto que usa la UI según distancia a la línea activa.
pub fn cue_font_size(distance: usize, is_mobile: bool, font_scale: f32) -> f32 {
    let base = match distance {
        0 => {
            if is_mobile {
                20.0
            } else {
                24.0
            }
        }
        1 => {
            if is_mobile {
                15.5
            } else {
                17.5
            }
        }
        2 => {
            if is_mobile {
                14.0
            } else {
                15.5
            }
        }
        _ => {
            if is_mobile {
                13.0
            } else {
                14.5
            }
        }
    };
    (base * font_scale).clamp(11.0, 34.0)
}

/// Calcula el offset vertical exacto para centrar la línea activa en el viewport
/// (ligeramente por encima del medio: 44% de la altura visible para leer versos entrantes).
pub fn compute_lyric_scroll_y(
    cues: &[LyricCue],
    active_idx: usize,
    panel_width: f32,
    viewport_height: f32,
    is_mobile: bool,
    font_scale: f32,
) -> f32 {
    let top_pad = (viewport_height * 0.40).max(90.0);
    let inner_w = (panel_width - LYRICS_PAD_H * 2.0 - 8.0).max(160.0);
    let mut y = top_pad + LYRICS_SPACING; // spacer superior + spacing inicial del column

    let mut active_h = 36.0_f32;
    for (i, cue) in cues.iter().enumerate() {
        let dist = i.abs_diff(active_idx);
        let sz = cue_font_size(dist, is_mobile, font_scale);
        let text_w = if dist == 0 {
            (inner_w - LYRICS_ACTIVE_TS_RESERVE).max(120.0)
        } else {
            inner_w
        };
        let wrapped = estimate_wrapped_lines(&cue.text, sz, text_w) as f32;
        let row_h = wrapped * sz * LYRICS_LINE_HEIGHT_REL + LYRICS_PAD_V * 2.0;

        if i == active_idx {
            active_h = row_h;
            break;
        }
        y += row_h + LYRICS_SPACING;
    }

    let line_center = y + active_h * 0.5;
    (line_center - viewport_height * 0.44).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_wrap_accounts_for_narrow_and_wide_panels() {
        let line = "Esta es una línea larga de prueba para verificar el salto automático exacto";
        let narrow = estimate_wrapped_lines(line, 18.0, 220.0);
        let wide = estimate_wrapped_lines(line, 18.0, 720.0);
        assert!(narrow >= 3, "narrow={narrow}");
        assert_eq!(wide, 1);
    }

    #[test]
    fn scroll_y_increases_monotonically_with_active_index() {
        let cues: Vec<LyricCue> = (0..12)
            .map(|i| LyricCue {
                time_ms: i * 4000,
                text: format!("Verso número {i} con algunas palabras adicionales para medir"),
            })
            .collect();
        let y0 = compute_lyric_scroll_y(&cues, 0, 680.0, 420.0, false, 1.0);
        let y4 = compute_lyric_scroll_y(&cues, 4, 680.0, 420.0, false, 1.0);
        let y10 = compute_lyric_scroll_y(&cues, 10, 680.0, 420.0, false, 1.0);
        assert!(y4 > y0);
        assert!(y10 > y4);
    }
}
