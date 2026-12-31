//! Procedural renderer: dynamic sky, 5 layers of parallax mountains/pines, atmospheric haze,
//! terrain, lanterns, the courier silhouette with scarf, and reusable vector UI helpers.

use std::f32::consts::{PI, TAU};

use macroquad::prelude::*;

use crate::player::Player;
use crate::terrain::{Rng, Terrain};

// ---------------------------------------------------------------------------
// Layout & palette
// ---------------------------------------------------------------------------

pub const BASE_W: f32 = 1280.0;
pub const BASE_H: f32 = 720.0;

#[derive(Clone, Copy)]
pub struct Viewport {
    /// Full logical canvas width (>= 1280) after aspect-preserving scaling.
    pub width: f32,
    /// Full logical canvas height (>= 720).
    pub height: f32,
    /// Left offset of the 1280x720 UI safe area inside the logical canvas.
    pub ox: f32,
    /// Top offset of the 1280x720 UI safe area inside the logical canvas.
    pub oy: f32,
    /// Physical pixels per logical unit.
    pub scale: f32,
}

impl Viewport {
    pub fn from_screen(screen_w: f32, screen_h: f32) -> Self {
        let sw = screen_w.max(1.0);
        let sh = screen_h.max(1.0);
        let scale = (sw / BASE_W).min(sh / BASE_H).max(0.05);
        let width = sw / scale;
        let height = sh / scale;
        let ox = ((width - BASE_W) * 0.5).max(0.0);
        let oy = ((height - BASE_H) * 0.5).max(0.0);
        Self {
            width,
            height,
            ox,
            oy,
            scale,
        }
    }

    /// Rect of a centered modal panel in the 1280x720 UI safe area.
    pub fn centered_rect(&self, w: f32, h: f32) -> Rect {
        let x = self.ox + (BASE_W - w) * 0.5;
        let y = self.oy + (BASE_H - h) * 0.5;
        Rect::new(x.round(), y.round(), w, h)
    }
}

#[derive(Clone, Copy)]
pub struct SkyPalette {
    pub top: Color,
    pub mid: Color,
    pub horizon: Color,
    pub sun: Color,
}

const SKY_KEYS: [SkyPalette; 4] = [
    // Sore: warm amber horizon under a dusty blue-violet sky.
    SkyPalette {
        top: Color::new(0.140, 0.198, 0.360, 1.0),
        mid: Color::new(0.541, 0.306, 0.455, 1.0),
        horizon: Color::new(0.969, 0.643, 0.439, 1.0),
        sun: Color::new(1.000, 0.878, 0.659, 1.0),
    },
    // Senja: rose-coral sunset with a deep indigo crown.
    SkyPalette {
        top: Color::new(0.086, 0.098, 0.251, 1.0),
        mid: Color::new(0.361, 0.188, 0.408, 1.0),
        horizon: Color::new(0.925, 0.424, 0.376, 1.0),
        sun: Color::new(1.000, 0.651, 0.439, 1.0),
    },
    // Malam: quiet navy night with a pale moon.
    SkyPalette {
        top: Color::new(0.024, 0.039, 0.106, 1.0),
        mid: Color::new(0.063, 0.102, 0.227, 1.0),
        horizon: Color::new(0.184, 0.216, 0.400, 1.0),
        sun: Color::new(0.804, 0.871, 0.961, 1.0),
    },
    // Fajar: soft lavender dawn and peach horizon.
    SkyPalette {
        top: Color::new(0.149, 0.227, 0.400, 1.0),
        mid: Color::new(0.447, 0.424, 0.620, 1.0),
        horizon: Color::new(0.973, 0.675, 0.533, 1.0),
        sun: Color::new(1.000, 0.843, 0.678, 1.0),
    },
];

pub fn sky_palette(phase: f32) -> SkyPalette {
    let p = phase.rem_euclid(1.0) * 4.0;
    let i = (p.floor() as usize) % 4;
    let j = (i + 1) % 4;
    let t = smooth01(p - p.floor());
    let a = SKY_KEYS[i];
    let b = SKY_KEYS[j];
    SkyPalette {
        top: mix(a.top, b.top, t),
        mid: mix(a.mid, b.mid, t),
        horizon: mix(a.horizon, b.horizon, t),
        sun: mix(a.sun, b.sun, t),
    }
}

#[inline]
pub fn mix(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    Color::new(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
        a.a + (b.a - a.a) * t,
    )
}

#[inline]
pub fn with_alpha(c: Color, a: f32) -> Color {
    Color::new(c.r, c.g, c.b, c.a * a.clamp(0.0, 1.0))
}

#[inline]
fn smooth01(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn hash32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^= x >> 16;
    x
}

// Palette shared by UI and effects.
pub const CREAM: Color = Color::new(1.0, 0.945, 0.855, 1.0);
pub const GOLD: Color = Color::new(1.0, 0.773, 0.431, 1.0);
pub const CORAL: Color = Color::new(1.0, 0.455, 0.373, 1.0);
pub const INK: Color = Color::new(0.043, 0.051, 0.118, 1.0);

// ---------------------------------------------------------------------------
// Bespoke procedural display typeface (5x7 grid, drawn as rounded strokes)
// ---------------------------------------------------------------------------

type Glyph = &'static [&'static [(u8, u8)]];

fn glyph(c: char) -> Glyph {
    match c {
        'A' => &[
            &[(0, 7), (0, 2), (1, 1), (2, 0), (3, 1), (4, 2), (4, 7)],
            &[(0, 4), (4, 4)],
        ],
        'B' => &[
            &[(0, 7), (0, 0), (3, 0), (4, 1), (4, 2), (3, 3), (0, 3)],
            &[(3, 3), (4, 4), (4, 6), (3, 7), (0, 7)],
        ],
        'C' => &[&[
            (4, 1),
            (3, 0),
            (1, 0),
            (0, 1),
            (0, 6),
            (1, 7),
            (3, 7),
            (4, 6),
        ]],
        'D' => &[&[(0, 0), (0, 7), (2, 7), (4, 5), (4, 2), (2, 0), (0, 0)]],
        'E' => &[&[(4, 0), (0, 0), (0, 7), (4, 7)], &[(0, 3), (3, 3)]],
        'F' => &[&[(4, 0), (0, 0), (0, 7)], &[(0, 3), (3, 3)]],
        'G' => &[&[
            (4, 1),
            (3, 0),
            (1, 0),
            (0, 1),
            (0, 6),
            (1, 7),
            (3, 7),
            (4, 6),
            (4, 4),
            (2, 4),
        ]],
        'H' => &[&[(0, 0), (0, 7)], &[(4, 0), (4, 7)], &[(0, 3), (4, 3)]],
        'I' => &[&[(1, 0), (3, 0)], &[(2, 0), (2, 7)], &[(1, 7), (3, 7)]],
        'J' => &[
            &[(1, 0), (4, 0)],
            &[(4, 0), (4, 6), (3, 7), (1, 7), (0, 6)],
        ],
        'K' => &[&[(0, 0), (0, 7)], &[(4, 0), (0, 3)], &[(1, 2), (4, 7)]],
        'L' => &[&[(0, 0), (0, 7), (4, 7)]],
        'M' => &[&[(0, 7), (0, 0), (2, 3), (4, 0), (4, 7)]],
        'N' => &[&[(0, 7), (0, 0), (4, 7), (4, 0)]],
        'O' => &[&[
            (1, 0),
            (3, 0),
            (4, 1),
            (4, 6),
            (3, 7),
            (1, 7),
            (0, 6),
            (0, 1),
            (1, 0),
        ]],
        'P' => &[&[(0, 7), (0, 0), (3, 0), (4, 1), (4, 3), (3, 4), (0, 4)]],
        'Q' => &[
            &[
                (1, 0),
                (3, 0),
                (4, 1),
                (4, 6),
                (3, 7),
                (1, 7),
                (0, 6),
                (0, 1),
                (1, 0),
            ],
            &[(2, 5), (4, 7)],
        ],
        'R' => &[
            &[(0, 7), (0, 0), (3, 0), (4, 1), (4, 3), (3, 4), (0, 4)],
            &[(2, 4), (4, 7)],
        ],
        'S' => &[&[
            (4, 1),
            (3, 0),
            (1, 0),
            (0, 1),
            (0, 2),
            (1, 3),
            (3, 4),
            (4, 5),
            (4, 6),
            (3, 7),
            (1, 7),
            (0, 6),
        ]],
        'T' => &[&[(0, 0), (4, 0)], &[(2, 0), (2, 7)]],
        'U' => &[&[(0, 0), (0, 6), (1, 7), (3, 7), (4, 6), (4, 0)]],
        'V' => &[&[(0, 0), (2, 7), (4, 0)]],
        'W' => &[&[(0, 0), (1, 7), (2, 4), (3, 7), (4, 0)]],
        'X' => &[&[(0, 0), (4, 7)], &[(4, 0), (0, 7)]],
        'Y' => &[&[(0, 0), (2, 3), (4, 0)], &[(2, 3), (2, 7)]],
        'Z' => &[&[(0, 0), (4, 0), (0, 7), (4, 7)]],
        '0' => &[&[
            (1, 0),
            (3, 0),
            (4, 1),
            (4, 6),
            (3, 7),
            (1, 7),
            (0, 6),
            (0, 1),
            (1, 0),
        ]],
        '1' => &[&[(1, 1), (2, 0), (2, 7)], &[(1, 7), (3, 7)]],
        '2' => &[&[(0, 1), (1, 0), (3, 0), (4, 1), (4, 2), (0, 7), (4, 7)]],
        '3' => &[
            &[(0, 1), (1, 0), (3, 0), (4, 1), (4, 2), (3, 3), (2, 3)],
            &[(3, 3), (4, 4), (4, 6), (3, 7), (1, 7), (0, 6)],
        ],
        '4' => &[&[(3, 7), (3, 0), (0, 5), (4, 5)]],
        '5' => &[&[
            (4, 0),
            (0, 0),
            (0, 3),
            (3, 3),
            (4, 4),
            (4, 6),
            (3, 7),
            (1, 7),
            (0, 6),
        ]],
        '6' => &[&[
            (4, 1),
            (3, 0),
            (1, 0),
            (0, 1),
            (0, 6),
            (1, 7),
            (3, 7),
            (4, 6),
            (4, 4),
            (3, 3),
            (0, 3),
        ]],
        '7' => &[&[(0, 0), (4, 0), (1, 7)]],
        '8' => &[
            &[(1, 0), (3, 0), (4, 1), (4, 2), (3, 3), (1, 3), (0, 2), (0, 1), (1, 0)],
            &[(1, 3), (0, 4), (0, 6), (1, 7), (3, 7), (4, 6), (4, 4), (3, 3)],
        ],
        '9' => &[&[
            (0, 6),
            (1, 7),
            (3, 7),
            (4, 6),
            (4, 1),
            (3, 0),
            (1, 0),
            (0, 1),
            (0, 3),
            (1, 4),
            (4, 4),
        ]],
        '.' => &[&[(2, 6), (2, 7)]],
        ',' => &[&[(2, 6), (1, 8)]],
        ':' => &[&[(2, 2), (2, 3)], &[(2, 5), (2, 6)]],
        '!' => &[&[(2, 0), (2, 4)], &[(2, 6), (2, 7)]],
        '?' => &[
            &[(0, 1), (1, 0), (3, 0), (4, 1), (4, 2), (2, 4), (2, 5)],
            &[(2, 6), (2, 7)],
        ],
        '-' => &[&[(0, 3), (4, 3)]],
        '+' => &[&[(2, 1), (2, 5)], &[(0, 3), (4, 3)]],
        '/' => &[&[(0, 7), (4, 0)]],
        '\\' => &[&[(0, 0), (4, 7)]],
        '=' => &[&[(0, 2), (4, 2)], &[(0, 4), (4, 4)]],
        '(' => &[&[(3, 0), (1, 2), (1, 5), (3, 7)]],
        ')' => &[&[(1, 0), (3, 2), (3, 5), (1, 7)]],
        '\'' => &[&[(2, 0), (1, 1)]],
        '"' => &[&[(1, 0), (1, 2)], &[(3, 0), (3, 2)]],
        '<' => &[&[(4, 0), (0, 3), (4, 6)]],
        '>' => &[&[(0, 0), (4, 3), (0, 6)]],
        '_' => &[&[(0, 7), (4, 7)]],
        '^' => &[&[(0, 2), (2, 0), (4, 2)]],
        _ => &[],
    }
}

fn display_advance(c: char, unit: f32, tracking: f32) -> f32 {
    let base = if c == ' ' { 2.8 } else { 4.0 };
    base * unit + tracking
}

/// Width in logical pixels of a display-type string.
pub fn display_width(text: &str, size: f32, tracking: f32) -> f32 {
    let unit = size / 7.0;
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() {
        return 0.0;
    }
    let mut w = 0.0;
    for (i, ch) in chars.iter().enumerate() {
        w += display_advance(*ch, unit, 0.0);
        if i + 1 < chars.len() {
            w += tracking;
        }
    }
    w
}

/// Draws text with the built-in geometric display face. `y` is the top of the capitals.
pub fn draw_display(text: &str, x: f32, y: f32, size: f32, color: Color, tracking: f32) -> f32 {
    let unit = size / 7.0;
    let thickness = (size * 0.092).max(1.35);
    let mut pen = x;

    for ch in text.chars() {
        let c = ch.to_ascii_uppercase();
        if c == ' ' {
            pen += display_advance(' ', unit, tracking);
            continue;
        }
        if c == '%' {
            let r = unit * 0.95;
            draw_circle_lines(pen + unit * 1.0, y + unit * 1.7, r, thickness * 0.75, color);
            draw_circle_lines(pen + unit * 3.0, y + unit * 5.2, r, thickness * 0.75, color);
            draw_line(
                pen + unit * 3.7,
                y + unit * 6.4,
                pen + unit * 0.3,
                y + unit * 0.6,
                thickness * 0.75,
                color,
            );
            pen += display_advance(c, unit, tracking);
            continue;
        }
        if c == '*' {
            draw_circle(pen + unit * 2.0, y + unit * 3.5, thickness * 0.62, color);
            pen += display_advance(c, unit, tracking);
            continue;
        }
        for polyline in glyph(c) {
            for pair in polyline.windows(2) {
                let (x0, y0) = pair[0];
                let (x1, y1) = pair[1];
                draw_line(
                    pen + x0 as f32 * unit,
                    y + y0 as f32 * unit,
                    pen + x1 as f32 * unit,
                    y + y1 as f32 * unit,
                    thickness,
                    color,
                );
            }
            // Rounded caps and joins.
            for (px, py) in polyline.iter() {
                draw_circle(
                    pen + *px as f32 * unit,
                    y + *py as f32 * unit,
                    thickness * 0.46,
                    color,
                );
            }
        }
        pen += display_advance(c, unit, tracking);
    }
    pen - x
}

pub fn draw_display_centered(text: &str, cx: f32, y: f32, size: f32, color: Color, tracking: f32) {
    let w = display_width(text, size, tracking);
    draw_display(text, cx - w * 0.5, y, size, color, tracking);
}

pub fn draw_display_right(text: &str, right: f32, y: f32, size: f32, color: Color, tracking: f32) {
    let w = display_width(text, size, tracking);
    draw_display(text, right - w, y, size, color, tracking);
}

// ---------------------------------------------------------------------------
// Body copy helpers (macroquad's built-in fallback font, wrapped manually)
// ---------------------------------------------------------------------------

pub fn body_width(text: &str, size: f32) -> f32 {
    measure_text(text, None, size.round() as u16, 1.0).width
}

/// Greedy word wrap using the measured width of the built-in font.
pub fn wrap_text(text: &str, size: f32, max_width: f32) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for raw_para in text.split('\n') {
        let para = raw_para.trim_end();
        if para.trim().is_empty() {
            out.push(String::new());
            continue;
        }
        let mut line = String::new();
        for word in para.split_whitespace() {
            let candidate = if line.is_empty() {
                word.to_string()
            } else {
                format!("{line} {word}")
            };
            if body_width(&candidate, size) <= max_width {
                line = candidate;
            } else if line.is_empty() {
                // Single word longer than the line: hard-break it.
                let mut chunk = String::new();
                for ch in word.chars() {
                    let test = format!("{chunk}{ch}");
                    if !chunk.is_empty() && body_width(&test, size) > max_width {
                        out.push(std::mem::take(&mut chunk));
                    }
                    chunk.push(ch);
                }
                line = chunk;
            } else {
                out.push(line);
                line = word.to_string();
            }
        }
        if !line.is_empty() {
            out.push(line);
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Procedural UI primitives (rounded rects, panels, buttons, scrims)
// ---------------------------------------------------------------------------

fn rounded_rect_points(rect: Rect, radius: f32) -> Vec<Vec2> {
    let r = radius.clamp(0.0, rect.w * 0.5).clamp(0.0, rect.h * 0.5);
    if r < 0.5 {
        return vec![
            vec2(rect.x, rect.y),
            vec2(rect.x + rect.w, rect.y),
            vec2(rect.x + rect.w, rect.y + rect.h),
            vec2(rect.x, rect.y + rect.h),
        ];
    }
    let segs = if r > 16.0 { 8 } else { 6 };
    let corners = [
        (rect.x + r, rect.y + r, PI),
        (rect.x + rect.w - r, rect.y + r, PI * 1.5),
        (rect.x + rect.w - r, rect.y + rect.h - r, 0.0),
        (rect.x + r, rect.y + rect.h - r, PI * 0.5),
    ];
    let mut pts = Vec::with_capacity(4 * (segs + 1));
    for (cx, cy, start) in corners {
        for s in 0..=segs {
            let a = start + (s as f32 / segs as f32) * (PI * 0.5);
            pts.push(vec2(cx + a.cos() * r, cy + a.sin() * r));
        }
    }
    pts
}

/// Anti-overlap convex fan fill: alpha is blended exactly once per pixel.
pub fn fill_rounded_rect(rect: Rect, radius: f32, color: Color) {
    if rect.w <= 0.0 || rect.h <= 0.0 || color.a <= 0.0 {
        return;
    }
    let pts = rounded_rect_points(rect, radius);
    let center = vec2(rect.x + rect.w * 0.5, rect.y + rect.h * 0.5);
    for i in 0..pts.len() {
        draw_triangle(center, pts[i], pts[(i + 1) % pts.len()], color);
    }
}

pub fn stroke_rounded_rect(rect: Rect, radius: f32, thickness: f32, color: Color) {
    if color.a <= 0.0 {
        return;
    }
    let pts = rounded_rect_points(rect, radius);
    for i in 0..pts.len() {
        let a = pts[i];
        let b = pts[(i + 1) % pts.len()];
        draw_line(a.x, a.y, b.x, b.y, thickness, color);
    }
}

pub fn draw_panel(rect: Rect, radius: f32, fill: Color, border: Color) {
    // Soft ambient shadow.
    fill_rounded_rect(
        Rect::new(rect.x - 16.0, rect.y - 10.0, rect.w + 32.0, rect.h + 34.0),
        radius + 16.0,
        Color::new(0.01, 0.015, 0.05, 0.22),
    );
    fill_rounded_rect(rect, radius, fill);
    stroke_rounded_rect(rect, radius, 1.4, border);
    // Faint top sheen.
    draw_line(
        rect.x + radius,
        rect.y + 1.6,
        rect.x + rect.w - radius,
        rect.y + 1.6,
        1.2,
        Color::new(1.0, 0.93, 0.82, 0.10),
    );
}

pub fn draw_pill(rect: Rect, fill: Color, border: Color) {
    fill_rounded_rect(rect, rect.h * 0.5, fill);
    stroke_rounded_rect(rect, rect.h * 0.5, 1.2, border);
}

/// Draws a pill button. Returns nothing; caller uses the same rect for hit testing.
pub fn draw_button(rect: Rect, label: &str, primary: bool, hovered: bool, enabled: bool, font_size: f32) {
    let radius = rect.h * 0.5;
    let tracking = font_size * 0.105;
    let label_y = rect.y + (rect.h - font_size) * 0.5 - 0.5;

    if !enabled {
        fill_rounded_rect(rect, radius, Color::new(0.2, 0.22, 0.34, 0.55));
        stroke_rounded_rect(rect, radius, 1.2, Color::new(0.5, 0.52, 0.66, 0.22));
        draw_display_centered(label, rect.x + rect.w * 0.5, label_y, font_size, Color::new(0.62, 0.64, 0.76, 0.55), tracking);
        return;
    }

    if primary {
        let glow = if hovered { 0.24 } else { 0.12 };
        fill_rounded_rect(
            Rect::new(rect.x - 6.0, rect.y - 6.0, rect.w + 12.0, rect.h + 12.0),
            radius + 6.0,
            Color::new(1.0, 0.67, 0.34, glow),
        );
        let base = if hovered {
            Color::new(1.0, 0.84, 0.54, 1.0)
        } else {
            Color::new(1.0, 0.76, 0.42, 1.0)
        };
        fill_rounded_rect(rect, radius, base);
        stroke_rounded_rect(rect, radius, 1.3, Color::new(1.0, 0.93, 0.78, 0.75));
        // Top gloss line.
        draw_line(
            rect.x + radius,
            rect.y + 2.2,
            rect.x + rect.w - radius,
            rect.y + 2.2,
            1.3,
            Color::new(1.0, 0.98, 0.9, 0.48),
        );
        draw_display_centered(label, rect.x + rect.w * 0.5, label_y, font_size, INK, tracking);
    } else {
        let fill = if hovered {
            Color::new(1.0, 0.66, 0.34, 0.20)
        } else {
            Color::new(0.055, 0.065, 0.15, 0.74)
        };
        let border = if hovered {
            Color::new(1.0, 0.78, 0.48, 0.78)
        } else {
            Color::new(1.0, 0.92, 0.82, 0.22)
        };
        fill_rounded_rect(rect, radius, fill);
        stroke_rounded_rect(rect, radius, 1.3, border);
        let text_col = if hovered { CREAM } else { Color::new(0.96, 0.91, 0.84, 0.93) };
        draw_display_centered(label, rect.x + rect.w * 0.5, label_y, font_size, text_col, tracking);
    }
}

/// Darkens the full viewport for modal overlays.
pub fn draw_scrim(view: &Viewport, alpha: f32) {
    draw_rectangle(
        0.0,
        0.0,
        view.width,
        view.height,
        Color::new(0.015, 0.02, 0.065, alpha),
    );
}

/// Gameplay HUD readability shading (top and bottom fades).
pub fn draw_hud_shading(view: &Viewport) {
    let top_h = 150.0;
    let strips = 8;
    for i in 0..strips {
        let t = i as f32 / strips as f32;
        let a = 0.34 * (1.0 - t).powf(1.5);
        draw_rectangle(0.0, t * top_h, view.width, top_h / strips as f32 + 1.0, Color::new(0.015, 0.02, 0.065, a));
    }
    let bot_h = 170.0;
    let y0 = view.height - bot_h;
    for i in 0..strips {
        let t = i as f32 / strips as f32;
        let a = 0.42 * t.powf(1.6);
        draw_rectangle(0.0, y0 + t * bot_h, view.width, bot_h / strips as f32 + 1.0, Color::new(0.015, 0.02, 0.065, a));
    }
}

/// Left-hand readability scrim for the main menu.
pub fn draw_menu_scrim(view: &Viewport, phase: f32) {
    let strips = 28;
    let total_w = 760.0;
    let sw = total_w / strips as f32;
    let tint = mix(Color::new(0.035, 0.045, 0.115, 1.0), sky_palette(phase).horizon, 0.06);
    for i in 0..strips {
        let x = view.ox + i as f32 * sw;
        let t = i as f32 / (strips - 1) as f32;
        let a = 0.86 * (1.0 - smooth01(t)).powf(1.35);
        draw_rectangle(x, 0.0, sw + 1.0, view.height, Color::new(tint.r, tint.g, tint.b, a));
    }
    // Gentle bottom fade for the footer.
    for i in 0..5 {
        let t = i as f32 / 5.0;
        draw_rectangle(
            0.0,
            view.height - 64.0 + t * 64.0,
            view.ox + 620.0,
            64.0 / 5.0 + 1.0,
            Color::new(0.02, 0.025, 0.07, 0.34 * t),
        );
    }
}

// ---------------------------------------------------------------------------
// Procedural sky, stars, moon/sun, clouds and parallax scenery
// ---------------------------------------------------------------------------

struct Star {
    x_norm: f32,
    y_norm: f32,
    size: f32,
    phase: f32,
    speed: f32,
}

struct Cloud {
    x_norm: f32,
    y: f32,
    rx: f32,
    ry: f32,
    speed: f32,
    phase: f32,
    alpha: f32,
}

struct PinePlacement {
    x_norm: f32,
    height: f32,
    width: f32,
}

struct SceneryLayer {
    tile: f32,
    parallax: f32,
    offset: f32,
    base_y: f32,
    amp: f32,
    haze: f32,
    base_color: Color,
    heights: Vec<f32>,
    pines: Vec<PinePlacement>,
}

impl SceneryLayer {
    #[allow(clippy::too_many_arguments)]
    fn generate(
        seed: u64,
        tile: f32,
        parallax: f32,
        offset: f32,
        base_y: f32,
        amp: f32,
        haze: f32,
        base_color: Color,
        samples: usize,
        peaks: usize,
        half_range: (f32, f32),
        height_range: (f32, f32),
        power_range: (f32, f32),
        noise: f32,
        pine_count: usize,
        pine_height: (f32, f32),
    ) -> Self {
        let mut rng = Rng::new(seed);
        let mut peak_defs = Vec::with_capacity(peaks);
        for _ in 0..peaks {
            peak_defs.push((
                rng.unit(),
                rng.range(half_range.0, half_range.1),
                rng.range(power_range.0, power_range.1),
                rng.range(height_range.0, height_range.1),
            ));
        }
        let ph1 = rng.unit() * TAU;
        let ph2 = rng.unit() * TAU;

        let mut heights = Vec::with_capacity(samples + 1);
        let mut max_h = 0.0001f32;
        for i in 0..=samples {
            let x = i as f32 / samples as f32;
            let mut h = 0.0f32;
            for (cx, half, pow, height) in &peak_defs {
                let dx = ((x - *cx + 0.5).rem_euclid(1.0) - 0.5).abs();
                if dx < *half {
                    let t = 1.0 - dx / *half;
                    h = h.max(height * t.powf(*pow));
                }
            }
            // Periodic low-frequency undulation keeps the tile seamless.
            let roll = 0.65 * (TAU * 2.0 * x + ph1).sin() + 0.35 * (TAU * 5.0 * x + ph2).cos();
            h = (h + noise * roll).max(0.0);
            max_h = max_h.max(h);
            heights.push(h);
        }
        for h in &mut heights {
            *h /= max_h;
        }

        let mut pines = Vec::with_capacity(pine_count);
        for k in 0..pine_count {
            let x_norm = (k as f32 + rng.range(0.12, 0.88)) / pine_count as f32;
            pines.push(PinePlacement {
                x_norm: x_norm.rem_euclid(1.0),
                height: rng.range(pine_height.0, pine_height.1),
                width: rng.range(0.82, 1.08),
            });
        }

        Self {
            tile,
            parallax,
            offset,
            base_y,
            amp,
            haze,
            base_color,
            heights,
            pines,
        }
    }
}

pub struct Renderer {
    stars: Vec<Star>,
    clouds: Vec<Cloud>,
    layers: Vec<SceneryLayer>,
    foreground: SceneryLayer,
}

impl Renderer {
    pub fn new() -> Self {
        let mut rng = Rng::new(0xD05C_C0DE_1234_5678);
        let mut stars = Vec::with_capacity(130);
        for _ in 0..130 {
            stars.push(Star {
                x_norm: rng.unit(),
                y_norm: rng.unit().powf(1.15),
                size: 0.75 + rng.unit() * 1.45,
                phase: rng.unit() * TAU,
                speed: 0.55 + rng.unit() * 1.7,
            });
        }
        let mut clouds = Vec::with_capacity(7);
        for i in 0..7 {
            clouds.push(Cloud {
                x_norm: (i as f32 * 0.173 + rng.range(0.0, 0.12)).fract(),
                y: rng.range(105.0, 335.0),
                rx: rng.range(85.0, 165.0),
                ry: rng.range(7.0, 17.0),
                speed: rng.range(1.6, 5.2),
                phase: rng.unit() * TAU,
                alpha: rng.range(0.07, 0.15),
            });
        }

        // Five depth layers: two hazy mountain ranges, two pine forest ridges and a dark foreground.
        let layers = vec![
            SceneryLayer::generate(
                0xA11C_E001,
                2800.0,
                0.045,
                140.0,
                486.0,
                252.0,
                0.60,
                Color::new(0.165, 0.196, 0.392, 1.0),
                116,
                9,
                (0.085, 0.185),
                (0.60, 1.00),
                (1.10, 1.65),
                0.075,
                0,
                (0.0, 0.0),
            ),
            SceneryLayer::generate(
                0xA11C_E002,
                2800.0,
                0.100,
                820.0,
                520.0,
                176.0,
                0.43,
                Color::new(0.118, 0.145, 0.310, 1.0),
                112,
                11,
                (0.060, 0.130),
                (0.48, 1.00),
                (1.30, 1.95),
                0.10,
                0,
                (0.0, 0.0),
            ),
            SceneryLayer::generate(
                0xF02E_5001,
                2400.0,
                0.22,
                320.0,
                548.0,
                54.0,
                0.26,
                Color::new(0.086, 0.122, 0.267, 1.0),
                72,
                10,
                (0.08, 0.16),
                (0.35, 0.90),
                (2.0, 2.6),
                0.16,
                44,
                (22.0, 48.0),
            ),
            SceneryLayer::generate(
                0xF02E_5002,
                2400.0,
                0.43,
                1120.0,
                592.0,
                46.0,
                0.12,
                Color::new(0.055, 0.086, 0.200, 1.0),
                64,
                9,
                (0.08, 0.18),
                (0.35, 0.90),
                (2.0, 2.7),
                0.14,
                27,
                (48.0, 100.0),
            ),
        ];
        let foreground = SceneryLayer::generate(
            0xF02E_FFFF,
            2200.0,
            1.18,
            610.0,
            0.0,
            22.0,
            0.025,
            Color::new(0.025, 0.035, 0.085, 1.0),
            52,
            8,
            (0.10, 0.20),
            (0.35, 0.95),
            (2.0, 3.0),
            0.20,
            110,
            (60.0, 122.0),
        );

        Self {
            stars,
            clouds,
            layers,
            foreground,
        }
    }

    // -----------------------------------------------------------------------
    // Sky
    // -----------------------------------------------------------------------

    pub fn draw_sky(&self, view: &Viewport, phase: f32, time: f32, cam_x: f32) {
        let pal = sky_palette(phase);
        let bands = 40;
        let bh = view.height / bands as f32;
        for i in 0..bands {
            let t = (i as f32 + 0.5) / bands as f32;
            let c = if t < 0.56 {
                mix(pal.top, pal.mid, smooth01(t / 0.56))
            } else {
                mix(pal.mid, pal.horizon, smooth01(((t - 0.56) / 0.44).min(1.0)))
            };
            draw_rectangle(0.0, i as f32 * bh, view.width, bh + 1.0, c);
        }

        // Night factor peaks around phase 0.5.
        let night = ((1.0 - (phase * TAU).cos()) * 0.5).powf(1.9);

        // Stars, visible mostly through late dusk, night and early dawn.
        if night > 0.015 {
            for s in &self.stars {
                let twinkle = 0.58 + 0.42 * (time * s.speed + s.phase).sin();
                let a = night * twinkle * 0.92;
                if a <= 0.012 {
                    continue;
                }
                let x = s.x_norm * view.width;
                let y = 12.0 + s.y_norm * 405.0;
                draw_circle(x, y, s.size * 1.9, Color::new(0.80, 0.88, 1.0, a * 0.14));
                draw_circle(x, y, s.size * 0.75, Color::new(0.95, 0.96, 1.0, a));
            }
        }

        // Sun: rises during Fajar (phase 0.72), sets around phase 0.28 (Senja).
        let dp = (phase + 0.28).rem_euclid(1.0);
        if dp < 0.56 {
            let u = (dp / 0.56).clamp(0.0, 1.0);
            let alpha = ((u / 0.10).min(1.0) * ((1.0 - u) / 0.12).min(1.0)).clamp(0.0, 1.0);
            let sx = view.ox + 400.0 + 640.0 * u;
            let sy = 420.0 - 35.0 - 190.0 * (PI * u).sin();
            let col = pal.sun;
            for (r, a) in [(160.0, 0.035), (118.0, 0.055), (86.0, 0.085), (62.0, 0.12)] {
                draw_circle(sx, sy, r, with_alpha(col, a * alpha));
            }
            draw_circle(sx, sy, 41.0, with_alpha(mix(col, Color::new(1.0, 0.96, 0.86, 1.0), 0.35), alpha));
            draw_circle(sx - 9.0, sy - 9.0, 22.0, with_alpha(Color::new(1.0, 0.98, 0.9, 1.0), 0.16 * alpha));
        }

        // Moon: arcs across the night sky.
        if (0.30..0.70).contains(&phase) {
            let u = ((phase - 0.30) / 0.40).clamp(0.0, 1.0);
            let alpha = ((u / 0.14).min(1.0) * ((1.0 - u) / 0.14).min(1.0)).clamp(0.0, 1.0);
            let mx = view.ox + 500.0 + 360.0 * u;
            let my = 420.0 - 92.0 - 135.0 * (PI * u).sin();
            let col = pal.sun;
            for (r, a) in [(125.0, 0.03), (84.0, 0.05), (54.0, 0.08)] {
                draw_circle(mx, my, r, with_alpha(col, a * alpha));
            }
            draw_circle(mx, my, 34.0, with_alpha(col, alpha));
            draw_circle(mx + 11.0, my - 6.0, 30.0, with_alpha(mix(pal.top, pal.mid, 0.35), 0.58 * alpha));
            draw_circle(mx - 9.0, my + 8.0, 3.2, with_alpha(Color::new(0.25, 0.30, 0.48, 1.0), 0.20 * alpha));
            draw_circle(mx - 15.0, my - 10.0, 2.2, with_alpha(Color::new(0.25, 0.30, 0.48, 1.0), 0.18 * alpha));
        }

        // Drifting, soft-lit cloud wisps.
        let cloud_color = mix(pal.horizon, pal.sun, 0.38);
        let span = view.width + 520.0;
        for c in &self.clouds {
            let base_x = c.x_norm * span;
            let x = (base_x - time * c.speed - cam_x * 0.012).rem_euclid(span) - 260.0;
            let bob = (time * 0.11 + c.phase).sin() * 4.0;
            let y = c.y + bob;
            let a = c.alpha * (0.72 + 0.28 * (1.0 - night));
            let col = with_alpha(cloud_color, a);
            draw_ellipse(x, y, c.rx, c.ry, 0.0, col);
            draw_ellipse(x + c.rx * 0.48, y + c.ry * 0.35, c.rx * 0.68, c.ry * 0.82, 0.0, col);
            draw_ellipse(x - c.rx * 0.52, y - c.ry * 0.2, c.rx * 0.55, c.ry * 0.68, 0.0, col);
        }
    }

    // -----------------------------------------------------------------------
    // Parallax scenery
    // -----------------------------------------------------------------------

    pub fn draw_scenery_back(&self, view: &Viewport, cam: Vec2, phase: f32, time: f32) {
        let pal = sky_palette(phase);
        for (i, layer) in self.layers.iter().enumerate() {
            self.draw_layer(layer, view, cam, pal.horizon, layer.base_y, false);
            match i {
                1 => {
                    let mist = mix(pal.horizon, Color::new(0.86, 0.88, 0.98, 1.0), 0.22);
                    draw_haze_band(view, 438.0, 132.0, mist, 0.20);
                    self.draw_mist(view, cam, time, 0.16, 468.0, mist, 0.055, 0);
                }
                2 => {
                    let mist = mix(pal.horizon, Color::new(0.86, 0.88, 0.98, 1.0), 0.28);
                    draw_haze_band(view, 498.0, 120.0, mist, 0.17);
                    self.draw_mist(view, cam, time, 0.30, 524.0, mist, 0.050, 3);
                }
                _ => {}
            }
        }
        self.draw_valley_haze(view, cam, phase, time);
    }

    pub fn draw_scenery_foreground(&self, view: &Viewport, cam: Vec2, phase: f32, time: f32) {
        let pal = sky_palette(phase);
        let base = view.height + 58.0;
        self.draw_layer(&self.foreground, view, cam, pal.horizon, base, true);
        // A few tall foreground grass blades for depth, kept away from the HUD edges.
        let grass_col = Color::new(0.035, 0.045, 0.105, 0.96);
        let span = 2400.0;
        let shift = (cam.x * 1.18 + 610.0).rem_euclid(span);
        let base_y = view.height + 34.0 - cam.y * 0.3;
        let mut x = -shift;
        while x < view.width + 40.0 {
            for k in 0..3 {
                let offset = k as f32 * 19.0;
                let h = 26.0 + ((hash32((x as i32 + k * 79) as u32) % 17) as f32) + k as f32 * 3.0;
                let sway = (time * 1.6 + x * 0.01 + k as f32).sin() * 3.5;
                draw_line(
                    x + offset,
                    base_y,
                    x + offset + sway - h * 0.2,
                    base_y - h,
                    2.6,
                    grass_col,
                );
            }
            x += span;
        }
    }

    fn draw_mist(
        &self,
        view: &Viewport,
        cam: Vec2,
        time: f32,
        parallax: f32,
        y: f32,
        color: Color,
        alpha: f32,
        seed: u32,
    ) {
        let span = view.width + 720.0;
        for i in 0..4 {
            let base = i as f32 * 370.0 + seed as f32 * 173.0;
            let x = (base - cam.x * parallax - time * (7.0 + i as f32 * 1.6 + seed as f32 * 0.7)).rem_euclid(span) - 360.0;
            let yy = y + (time * 0.23 + i as f32 * 1.7 + seed as f32).sin() * 6.0;
            draw_ellipse(x, yy, 250.0 + (i as f32 * 23.0), 21.0 + seed as f32, 0.0, with_alpha(color, alpha));
        }
    }

    fn draw_valley_haze(&self, view: &Viewport, cam: Vec2, phase: f32, time: f32) {
        let pal = sky_palette(phase);
        let deep = Color::new(0.16, 0.18, 0.38, 1.0);
        let col = mix(pal.horizon, deep, 0.42);
        let top = 546.0;
        let bands = 10;
        let bh = ((view.height + 14.0 - top) / bands as f32).max(1.0);
        for i in 0..bands {
            let t = (i as f32 + 0.5) / bands as f32;
            let a = 0.64 * t.powf(0.85);
            draw_rectangle(0.0, top + i as f32 * bh, view.width, bh + 1.5, with_alpha(col, a));
        }
        let fog = mix(col, Color::new(0.86, 0.88, 0.98, 1.0), 0.28);
        let span = view.width + 800.0;
        for i in 0..5 {
            let x = (i as f32 * 340.0 - cam.x * 0.55 - time * (9.0 + i as f32 * 1.5)).rem_euclid(span) - 400.0;
            let y = 606.0 + ((i as f32 * 1.9 + time * 0.2).sin()) * 9.0;
            draw_ellipse(x, y, 270.0, 26.0, 0.0, with_alpha(fog, 0.05));
        }
    }

    fn draw_layer(
        &self,
        layer: &SceneryLayer,
        view: &Viewport,
        cam: Vec2,
        horizon: Color,
        base: f32,
        foreground: bool,
    ) {
        let ridge_color = mix(layer.base_color, horizon, layer.haze);
        let pine_color = if foreground {
            ridge_color
        } else {
            mix(ridge_color, Color::new(0.025, 0.035, 0.085, 1.0), 0.15)
        };
        let base_y = base + cam.y * (0.10 + layer.parallax * 0.22);
        let n = layer.heights.len() - 1;
        let step = layer.tile / n as f32;
        let bottom = view.height + 12.0;
        let scroll = (cam.x * layer.parallax + layer.offset).rem_euclid(layer.tile);
        let mut x0 = -scroll - layer.tile;

        while x0 < view.width + 8.0 {
            // Filled ridge silhouette.
            for i in 0..n {
                if i + 1 >= layer.heights.len() {
                    break;
                }
                let ax = x0 + i as f32 * step;
                let bx = ax + step;
                let ay = base_y - layer.heights[i] * layer.amp;
                let by = base_y - layer.heights[i + 1] * layer.amp;
                if bx < -4.0 || ax > view.width + 4.0 {
                    continue;
                }
                let a = vec2(ax, ay);
                let b = vec2(bx, by);
                let c = vec2(bx, bottom);
                let d = vec2(ax, bottom);
                draw_triangle(a, b, c, ridge_color);
                draw_triangle(a, c, d, ridge_color);
            }

            // Pine silhouettes planted on the ridge.
            for p in &layer.pines {
                let px = x0 + p.x_norm * layer.tile;
                if px < -p.height || px > view.width + p.height {
                    continue;
                }
                let f = p.x_norm * n as f32;
                let idx = (f.floor() as usize).min(n.saturating_sub(1));
                let t = f - f.floor();
                let h0 = layer.heights[idx];
                let h1 = layer.heights[(idx + 1).min(n)];
                let ridge_y = base_y - (h0 + (h1 - h0) * t) * layer.amp + 3.0;
                draw_pine(px, ridge_y, p.height, p.width, pine_color);
            }

            x0 += layer.tile;
        }
    }
}

fn draw_pine(x: f32, base_y: f32, height: f32, width_ratio: f32, color: Color) {
    let trunk_w = (height * 0.05).clamp(1.2, 4.2);
    draw_rectangle(x - trunk_w * 0.5, base_y - height * 0.20, trunk_w, height * 0.22, color);
    let tiers = 4;
    for k in 0..tiers {
        let kf = k as f32;
        let top = base_y - height + kf * height * 0.165;
        let bottom = base_y - height * 0.76 + kf * height * 0.205;
        let half = height * width_ratio * (0.105 + 0.088 * kf);
        draw_triangle(
            vec2(x, top),
            vec2(x - half, bottom),
            vec2(x + half, bottom),
            color,
        );
    }
}

fn draw_haze_band(view: &Viewport, y: f32, height: f32, color: Color, alpha: f32) {
    let strips = 8;
    let sh = height / strips as f32;
    for i in 0..strips {
        let t = (i as f32 + 0.5) / strips as f32;
        let a = alpha * (PI * t).sin().powf(0.75);
        draw_rectangle(0.0, y + i as f32 * sh, view.width, sh + 1.0, with_alpha(color, a));
    }
}

// ---------------------------------------------------------------------------
// Gameplay world: ground pieces, grass, sharp rocks, lanterns
// ---------------------------------------------------------------------------

impl Renderer {
    pub fn draw_world(&self, view: &Viewport, cam: Vec2, terrain: &Terrain, phase: f32, time: f32) {
        let pal = sky_palette(phase);
        let body_col = Color::new(0.055, 0.064, 0.148, 1.0);
        let soil_col = mix(body_col, pal.horizon, 0.16);
        let rim_col = mix(Color::new(0.42, 0.43, 0.68, 1.0), pal.horizon, 0.36);
        let edge_light = with_alpha(mix(pal.sun, Color::new(1.0, 1.0, 1.0, 1.0), 0.15), 0.55);
        let grass_col = mix(rim_col, Color::new(0.16, 0.22, 0.34, 1.0), 0.42);
        let bottom = view.height + 60.0;

        for piece in &terrain.pieces {
            let start_x = piece.x - cam.x;
            let end_x = piece.end_x() - cam.x;
            if end_x < -40.0 || start_x > view.width + 40.0 {
                continue;
            }
            let n = piece.heights.len().saturating_sub(1);
            if n == 0 {
                continue;
            }

            for i in 0..n {
                let ax = piece.x + i as f32 * piece.step - cam.x;
                let bx = ax + piece.step;
                if bx < -4.0 || ax > view.width + 4.0 {
                    continue;
                }
                let ay = piece.heights[i] - cam.y;
                let by = piece.heights[i + 1] - cam.y;
                let a = vec2(ax, ay);
                let b = vec2(bx, by);
                let c = vec2(bx, bottom);
                let d = vec2(ax, bottom);
                draw_triangle(a, b, c, body_col);
                draw_triangle(a, c, d, body_col);

                // Topsoil band catches a hint of the sky.
                let sa = vec2(ax, ay + 23.0);
                let sb = vec2(bx, by + 23.0);
                draw_triangle(a, b, sb, soil_col);
                draw_triangle(a, sb, sa, soil_col);

                // Warm rim + thin sunlit edge.
                draw_line(ax, ay, bx, by, 3.0, rim_col);
                draw_line(ax, ay - 1.9, bx, by - 1.9, 1.15, edge_light);
            }

            // Grassy tufts and tiny wildflowers.
            for i in 0..piece.heights.len() {
                let wx = piece.x + i as f32 * piece.step;
                let sx = wx - cam.x;
                if sx < -24.0 || sx > view.width + 24.0 {
                    continue;
                }
                let sy = piece.heights[i] - cam.y;
                let slope = if i + 1 < piece.heights.len() {
                    (piece.heights[i + 1] - piece.heights[i]) / piece.step
                } else if i > 0 {
                    (piece.heights[i] - piece.heights[i - 1]) / piece.step
                } else {
                    0.0
                };
                let h1 = hash32(piece.seed ^ (i as u32).wrapping_mul(0x9E37_79B1));
                let h2 = hash32(h1 ^ 0xA511_E9B3);

                if h1 % 100 < 84 {
                    for k in 0..2 {
                        let bits = h1.rotate_left(k * 9);
                        let dx = (((bits & 0xFF) as f32 / 255.0) - 0.5) * 18.0;
                        // Keep blades inside this ground piece.
                        let dx = dx.clamp((piece.x - wx).max(-11.0), (piece.end_x() - wx).min(11.0));
                        let bx = sx + dx;
                        let by = sy + slope * dx;
                        let len = 4.2 + ((bits >> 8) & 7) as f32 * 0.95;
                        let lean = (time * 2.0 + wx * 0.035 + k as f32 * 1.7).sin() * 1.5 - 1.2;
                        draw_line(bx, by + 0.5, bx + lean, by - len, 1.5, with_alpha(grass_col, 0.92));
                        if k == 0 {
                            draw_line(bx + 2.0, by + 0.5, bx + 2.0 + lean * 0.5, by - len * 0.72, 1.2, with_alpha(grass_col, 0.72));
                        }
                    }
                }
                if h2 % 100 < 10 {
                    let dx = (((h2 >> 8) & 0xFF) as f32 / 255.0 - 0.5) * 12.0;
                    let fx = sx + dx;
                    let fy = sy + slope * dx - 8.0 - ((h2 >> 16) & 3) as f32 * 0.9;
                    draw_line(fx, fy + 5.0, fx, fy, 1.1, with_alpha(grass_col, 0.8));
                    draw_circle(fx, fy, 1.7, with_alpha(pal.sun, 0.92));
                }
            }
        }

        // Hazards first, then glowing lanterns on top for maximum readability.
        for hazard in &terrain.hazards {
            if hazard.broken {
                continue;
            }
            let sx = hazard.x - cam.x;
            if sx < -50.0 || sx > view.width + 50.0 {
                continue;
            }
            self.draw_hazard(hazard, sx, hazard.y - cam.y, phase);
        }

        for lantern in &terrain.lanterns {
            if lantern.collected {
                continue;
            }
            let sx = lantern.x - cam.x;
            if sx < -60.0 || sx > view.width + 60.0 {
                continue;
            }
            self.draw_lantern(sx, lantern.y - cam.y, time, lantern.phase);
        }
    }

    fn draw_hazard(&self, hazard: &crate::terrain::Hazard, x: f32, y: f32, phase: f32) {
        let pal = sky_palette(phase);
        let h = hazard.height;
        let base = Color::new(0.050, 0.062, 0.145, 1.0);
        let dark = Color::new(0.032, 0.042, 0.108, 1.0);
        let facet = Color::new(0.165, 0.195, 0.360, 1.0);
        let shift = ((hazard.seed & 7) as f32 - 3.5) * 0.35;

        // Ground contact shadow.
        draw_ellipse(x, y + 3.0, 23.0, 5.0, 0.0, Color::new(0.01, 0.012, 0.05, 0.38));

        // Three sharp shards clustered into one jagged silhouette.
        draw_triangle(vec2(x - 17.5, y + 2.0), vec2(x - 9.0, y - h * 0.58), vec2(x - 1.0, y + 2.0), dark);
        draw_triangle(vec2(x + 3.0, y + 2.0), vec2(x + 11.0 + shift, y - h * 0.72), vec2(x + 18.0, y + 2.0), dark);
        draw_triangle(vec2(x - 5.0, y + 2.0), vec2(x + 2.0 + shift, y - h), vec2(x + 13.0, y + 2.0), base);
        // Lighter inner facet catches the last light.
        draw_triangle(
            vec2(x + 2.0 + shift, y - h),
            vec2(x + 2.4 + shift, y - h * 0.34),
            vec2(x + 9.0, y + 2.0),
            facet,
        );
        draw_triangle(
            vec2(x - 11.0, y + 2.0),
            vec2(x - 8.4, y - h * 0.48),
            vec2(x - 5.2, y + 2.0),
            facet,
        );

        // Rim-light edges make the hazard legible against the dark ground.
        let rim = with_alpha(mix(pal.horizon, Color::new(1.0, 0.55, 0.40, 1.0), 0.45), 0.72);
        draw_line(x - 17.0, y + 0.5, x - 9.0, y - h * 0.58, 1.5, with_alpha(rim, 0.55));
        draw_line(x - 4.6, y + 0.5, x + 2.0 + shift, y - h, 2.0, rim);
        draw_line(x + 2.0 + shift, y - h, x + 10.5 + shift, y - h * 0.72, 1.5, with_alpha(rim, 0.45));
        draw_circle(x + 2.0 + shift, y - h, 1.6, with_alpha(pal.sun, 0.8));
    }

    fn draw_lantern(&self, x: f32, y: f32, time: f32, phase: f32) {
        let bob = (time * 2.15 + phase).sin() * 4.2;
        let y = y + bob;
        let pulse = 0.82 + 0.18 * (time * 3.0 + phase * 1.4).sin();
        let halo = Color::new(1.0, 0.64, 0.28, 1.0);
        // Layered translucent discs create a soft bloom without a shader.
        draw_circle(x, y, 34.0 * (0.94 + 0.06 * pulse), with_alpha(halo, 0.050 * pulse));
        draw_circle(x, y, 21.0 * (0.95 + 0.05 * pulse), with_alpha(halo, 0.095 * pulse));
        draw_circle(x, y, 12.5, with_alpha(halo, 0.19 * pulse));
        // Tiny paper lantern body.
        draw_circle(x, y, 5.8, Color::new(1.0, 0.88, 0.62, 0.98));
        draw_circle(x - 1.6, y - 1.8, 2.8, Color::new(1.0, 0.97, 0.86, 0.94));
        let cap = Color::new(0.74, 0.42, 0.24, 0.92);
        draw_line(x - 3.6, y - 7.0, x + 3.6, y - 7.0, 1.9, cap);
        draw_line(x - 3.0, y + 6.6, x + 3.0, y + 6.6, 1.8, cap);
        draw_line(x - 3.2, y - 7.0, x - 4.3, y - 9.0, 1.4, cap);
        draw_line(x + 3.2, y - 7.0, x + 4.3, y - 9.0, 1.4, cap);
        draw_line(x, y + 6.8, x, y + 11.5 + (time * 3.0 + phase).sin() * 0.8, 1.3, with_alpha(cap, 0.65));
    }
}

// ---------------------------------------------------------------------------
// The courier: silhouette, satchel, animated legs and verlet scarf ribbon
// ---------------------------------------------------------------------------

impl Renderer {
    pub fn draw_player(&self, view: &Viewport, cam: Vec2, player: &Player, phase: f32) {
        if !player.alive {
            return;
        }
        let sx = player.pos.x - cam.x;
        let sy = player.pos.y - cam.y;
        if sx < -110.0 || sx > view.width + 110.0 {
            return;
        }

        let pal = sky_palette(phase);
        let body_col = Color::new(0.048, 0.056, 0.128, 1.0);
        let body_back = Color::new(0.036, 0.043, 0.102, 1.0);
        let dashing = player.is_dashing();
        let surge = player.surge_blend.clamp(0.0, 1.0);
        let anim = player.anim_time;

        let scarf_head = mix(
            Color::new(1.0, 0.47, 0.35, 1.0),
            Color::new(1.0, 0.82, 0.48, 1.0),
            surge,
        );
        let scarf_tail = mix(
            Color::new(0.78, 0.19, 0.33, 1.0),
            Color::new(0.95, 0.42, 0.34, 1.0),
            surge,
        );

        // Dash afterimages.
        for g in &player.ghosts {
            let gs = vec2(g.pos.x - cam.x, g.pos.y - cam.y);
            if gs.x < -80.0 || gs.x > view.width + 80.0 {
                continue;
            }
            let k = (g.life / g.max_life).clamp(0.0, 1.0);
            let col = Color::new(1.0, 0.68, 0.38, k.powf(1.5) * 0.26);
            let hip = gs + vec2(0.0, -21.0);
            let dir = vec2(g.lean.sin(), -g.lean.cos());
            let shoulder = hip + dir * 24.0;
            let head = shoulder + dir * 10.0;
            draw_line(hip.x, hip.y, shoulder.x, shoulder.y, 15.0, col);
            draw_circle(shoulder.x, shoulder.y, 7.0, col);
            draw_circle(head.x, head.y, 8.0, col);
            let knee = hip + vec2(-9.0, 9.0);
            let foot = hip + vec2(-21.0, 15.0);
            draw_line(hip.x, hip.y, knee.x, knee.y, 5.2, col);
            draw_line(knee.x, knee.y, foot.x, foot.y, 4.4, col);
        }

        // Warm aura when "Arus Senja" (momentum surge) is active.
        if surge > 0.02 {
            draw_circle(sx, sy - 28.0, 42.0, Color::new(1.0, 0.68, 0.36, 0.045 * surge));
            draw_circle(sx, sy - 28.0, 27.0, Color::new(1.0, 0.78, 0.48, 0.060 * surge));
        }

        // Contact shadow.
        if player.grounded {
            draw_ellipse(sx, sy + 2.0, 19.0, 4.6, 0.0, Color::new(0.01, 0.012, 0.05, 0.33));
        }

        // Scarf ribbon, trailing behind the torso.
        let points: Vec<Vec2> = player
            .scarf
            .points
            .iter()
            .map(|p| vec2(p.pos.x - cam.x, p.pos.y - cam.y))
            .collect();
        let last = points.len().saturating_sub(1);
        for i in 0..last {
            let t = if last <= 1 {
                0.0
            } else {
                i as f32 / (last - 1) as f32
            };
            let width = 5.8 * (1.0 - t).powf(0.80) + 1.6;
            let col = mix(scarf_head, scarf_tail, t);
            let a = points[i];
            let b = points[i + 1];
            if surge > 0.03 {
                draw_line(a.x, a.y, b.x, b.y, width + 5.0, Color::new(1.0, 0.72, 0.36, 0.10 * surge));
            }
            draw_line(a.x, a.y, b.x, b.y, width, col);
            if i > 0 {
                draw_circle(a.x, a.y, width * 0.5, col);
            }
        }
        if let Some(tail) = points.last() {
            draw_circle(tail.x, tail.y, 1.55, scarf_tail);
        }

        let hip = player.hip() - cam;
        let shoulder = player.shoulder() - cam;
        let head = player.head_center() - cam;
        let torso = (shoulder - hip).normalize_or_zero();
        let normal = vec2(-torso.y, torso.x);

        let draw_leg = |knee: Vec2, foot: Vec2, col: Color| {
            draw_line(hip.x, hip.y, knee.x, knee.y, 5.4, col);
            draw_line(knee.x, knee.y, foot.x, foot.y, 4.6, col);
            draw_circle(knee.x, knee.y, 2.65, col);
            draw_line(foot.x - 1.8, foot.y + 1.4, foot.x + 5.0, foot.y + 1.4, 3.4, col);
        };

        if dashing {
            // Streamlined airborne sprint: both legs trail behind the leaning torso.
            let knee_a = hip + vec2(-9.0, 9.0);
            let foot_a = hip + vec2(-21.0, 15.0);
            draw_leg(knee_a, foot_a, body_back);
            let knee_b = hip + vec2(-1.0, 10.0);
            let foot_b = hip + vec2(-8.0, 15.5);
            draw_leg(knee_b, foot_b, body_col);
        } else if player.grounded {
            // Cyclic running stride.
            let legs = [(std::f32::consts::PI, body_back), (0.0, body_col)];
            for (off, col) in legs {
                let ph = player.run_phase + off;
                let stride = ph.sin();
                let lift = (-ph.cos()).max(0.0);
                let foot = vec2(sx + stride * 15.0, sy - lift * 7.0 - 1.0);
                let knee = vec2((hip.x + foot.x) * 0.5 + 5.5, (hip.y + foot.y) * 0.5 - 1.4);
                draw_leg(knee, foot, col);
            }
        } else {
            // Airborne pose: front knee tucked, back leg trailing.
            let rising = player.vel.y < 0.0;
            let back_foot = if rising {
                vec2(sx - 12.5, sy - 5.0)
            } else {
                vec2(sx - 11.0, sy - 1.0)
            };
            let back_knee = vec2((hip.x + back_foot.x) * 0.5 - 1.5, (hip.y + back_foot.y) * 0.5 + 0.5);
            draw_leg(back_knee, back_foot, body_back);

            let lead_foot = if rising {
                vec2(sx + 10.0, sy - 7.0)
            } else {
                vec2(sx + 11.0, sy - 2.0)
            };
            let lead_knee = vec2((hip.x + lead_foot.x) * 0.5 + 6.6, (hip.y + lead_foot.y) * 0.5 - 2.0);
            draw_leg(lead_knee, lead_foot, body_col);
        }

        // Fluttering coat tail.
        let flutter = (anim * 6.4).sin() * 1.8;
        let tail_ext = if dashing {
            12.0
        } else if player.grounded {
            4.0
        } else {
            7.0
        };
        draw_triangle(
            hip + vec2(-2.0, -2.5),
            hip + vec2(-13.0 - tail_ext, 8.5 + flutter * 0.6),
            hip + vec2(-2.5, 9.2),
            body_col,
        );

        // Torso (thick capsule-like line with rounded joints).
        draw_line(hip.x, hip.y, shoulder.x, shoulder.y, 15.5, body_col);
        draw_circle(hip.x, hip.y, 7.2, body_col);
        draw_circle(shoulder.x, shoulder.y, 7.4, body_col);

        // Rim light along the leading edge.
        let rim_a = hip + normal * 6.2;
        let rim_b = shoulder + normal * 6.9;
        draw_line(
            rim_a.x,
            rim_a.y,
            rim_b.x,
            rim_b.y,
            1.45,
            with_alpha(
                mix(Color::new(0.96, 0.63, 0.44, 1.0), Color::new(1.0, 0.82, 0.52, 1.0), surge * 0.65),
                0.36 + 0.32 * surge,
            ),
        );

        // Messenger satchel + shoulder strap + little buckle.
        let bag_c = hip - normal * 8.2 + torso * 4.0;
        draw_line(
            shoulder.x - normal.x * 1.5,
            shoulder.y - normal.y * 1.5,
            bag_c.x,
            bag_c.y,
            2.0,
            Color::new(0.24, 0.27, 0.46, 0.88),
        );
        let bag_rect = Rect::new(bag_c.x - 5.6, bag_c.y - 5.0, 11.2, 10.4);
        fill_rounded_rect(bag_rect, 3.0, Color::new(0.105, 0.13, 0.265, 1.0));
        stroke_rounded_rect(bag_rect, 3.0, 1.0, Color::new(0.36, 0.40, 0.62, 0.70));
        draw_circle(
            bag_c.x + 2.3,
            bag_c.y,
            1.45,
            mix(Color::new(1.0, 0.72, 0.40, 1.0), Color::new(1.0, 0.90, 0.62, 1.0), surge),
        );

        // Windswept hood tip, head and cap brim.
        let hood_flutter = (anim * 7.2).sin() * 1.2;
        draw_triangle(
            head + vec2(-5.0, -5.2),
            head + vec2(-13.0 - if dashing { 4.5 } else { 0.0 }, -9.2 + hood_flutter),
            head + vec2(-0.5, -8.0),
            body_col,
        );
        draw_circle(head.x, head.y, 8.2, body_col);
        let brim_a = head + torso * 6.8 + normal * 0.5;
        let brim_b = head + torso * 6.2 + normal * 9.8;
        draw_line(brim_a.x, brim_a.y, brim_b.x, brim_b.y, 3.1, body_col);

        // Single warm eye glint looking toward the horizon.
        let eye = head + torso * 0.5 + normal * 4.6;
        draw_circle(eye.x, eye.y, 4.2, with_alpha(pal.sun, 0.16));
        draw_circle(
            eye.x,
            eye.y,
            1.65,
            mix(pal.sun, Color::new(1.0, 1.0, 0.9, 1.0), 0.25),
        );

        // Scarf wrapped snugly around the neck, with the knot on the trailing side.
        let neck = shoulder + torso * 1.5;
        let wrap_a = neck - normal * 4.8 - torso * 1.2;
        let wrap_b = neck + normal * 4.2 + torso * 0.5;
        draw_line(wrap_a.x, wrap_a.y, wrap_b.x, wrap_b.y, 5.8, scarf_head);
        draw_circle(wrap_a.x, wrap_a.y, 2.9, scarf_head);
        draw_circle(
            wrap_b.x,
            wrap_b.y,
            2.7,
            mix(scarf_head, Color::new(1.0, 0.86, 0.62, 1.0), 0.2),
        );
    }
}

// ---------------------------------------------------------------------------
// Post effects: vignette, speed streaks, warm dusk wash
// ---------------------------------------------------------------------------

impl Renderer {
    /// Soft screen-edge vignette plus a subtle warm wash near the horizon.
    pub fn draw_post(&self, view: &Viewport, phase: f32, speed_ratio: f32) {
        let pal = sky_palette(phase);
        // Edge darkening: thin strips along each border, stacked for a gradient falloff.
        let layers = 7usize;
        let depth_x = 210.0;
        let depth_y = 170.0;
        for i in 0..layers {
            let t = i as f32 / layers as f32;
            let a = 0.30 * (1.0 - t).powf(2.1);
            let col = Color::new(0.012, 0.016, 0.055, a);
            let sw = depth_x / layers as f32;
            let sh = depth_y / layers as f32;
            let inset_x = t * depth_x;
            let inset_y = t * depth_y;
            draw_rectangle(inset_x, 0.0, sw + 1.0, view.height, col);
            draw_rectangle(view.width - inset_x - sw - 1.0, 0.0, sw + 1.0, view.height, col);
            draw_rectangle(0.0, inset_y, view.width, sh + 1.0, col);
            draw_rectangle(0.0, view.height - inset_y - sh - 1.0, view.width, sh + 1.0, col);
        }

        // A faint horizon colour wash ties the sky to the terrain.
        let wash = with_alpha(pal.horizon, 0.035);
        draw_rectangle(0.0, 380.0, view.width, 220.0, wash);

        // Speed streaks during a dash / surge: tasteful, sparse, horizontal.
        if speed_ratio > 0.02 {
            let count = (speed_ratio * 16.0).round() as usize;
            let span = view.width + 240.0;
            let col = mix(Color::new(1.0, 0.82, 0.58, 1.0), Color::new(1.0, 0.55, 0.38, 1.0), 0.35);
            for i in 0..count {
                let h1 = hash32(0x51EE_D000u32.wrapping_add(i as u32 * 977));
                let h2 = hash32(h1 ^ 0x9E37_79B9);
                let y = 160.0 + ((h1 & 0x3FF) as f32 / 1023.0) * 420.0;
                let len = 70.0 + ((h2 & 0xFF) as f32 / 255.0) * 160.0;
                let x = (h1 >> 10) as f32 / 4_194_303.0 * span;
                let a = speed_ratio * (0.10 + 0.16 * ((h2 >> 8) & 0xFF) as f32 / 255.0);
                draw_line(x, y, x + len, y, 1.4, with_alpha(col, a));
                draw_line(x + 14.0, y + 4.0, x + len * 0.7, y + 4.0, 1.0, with_alpha(col, a * 0.6));
            }
        }
    }
}

impl Default for Renderer {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn viewport_keeps_safe_area_and_scale() {
        let v = Viewport::from_screen(1920.0, 1080.0);
        assert!((v.scale - 1.5).abs() < 1e-4);
        assert!((v.width - 1280.0).abs() < 1e-3);
        assert!((v.height - 720.0).abs() < 1e-3);
        assert!((v.ox).abs() < 1e-4);

        let wide = Viewport::from_screen(2560.0, 1080.0);
        assert!((wide.height - 720.0).abs() < 1e-3);
        assert!(wide.width > 1600.0);
        assert!((wide.ox - (wide.width - 1280.0) * 0.5).abs() < 1e-3);
    }

    #[test]
    fn palette_interpolates_cyclically() {
        let a = sky_palette(0.0);
        let b = sky_palette(1.0);
        assert!((a.top.r - b.top.r).abs() < 1e-4);
        assert!((a.horizon.g - b.horizon.g).abs() < 1e-4);
        assert!(!display_width("DUSK", 40.0, 4.0).is_finite() || display_width("DUSK", 40.0, 4.0) > 0.0);
    }
}

