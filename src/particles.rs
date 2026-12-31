//! Ambient fireflies, wind-blown motes and transient world effects (dust, sparks, rings, popup text).

use macroquad::prelude::*;

use crate::renderer::{draw_display_centered, Viewport};

const FIREFLY_COUNT: usize = 38;
const MOTE_COUNT: usize = 26;
const WARM_GOLD: Color = Color::new(1.0, 0.82, 0.48, 1.0);
const WARM_CREAM: Color = Color::new(1.0, 0.94, 0.78, 1.0);
const CORAL: Color = Color::new(1.0, 0.48, 0.38, 1.0);
const MINT_GOLD: Color = Color::new(0.86, 1.0, 0.62, 1.0);
const DUST_COLOR: Color = Color::new(0.82, 0.73, 0.68, 1.0);

struct Firefly {
    x_norm: f32,
    y_norm: f32,
    phase: f32,
    speed: f32,
    size: f32,
    parallax: f32,
    drift: f32,
    greenish: bool,
}

struct Mote {
    x_norm: f32,
    y_norm: f32,
    phase: f32,
    size: f32,
    speed: f32,
}

struct Dust {
    pos: Vec2,
    vel: Vec2,
    life: f32,
    max_life: f32,
    radius: f32,
    color: Color,
}

struct Spark {
    pos: Vec2,
    vel: Vec2,
    life: f32,
    max_life: f32,
    size: f32,
    color: Color,
    gravity: f32,
    drag: f32,
}

pub struct Ring {
    pub pos: Vec2,
    radius: f32,
    max_radius: f32,
    life: f32,
    max_life: f32,
    color: Color,
    thickness: f32,
}

struct FloatingText {
    pos: Vec2,
    text: String,
    life: f32,
    max_life: f32,
    color: Color,
    size: f32,
}

pub struct Particles {
    fireflies: Vec<Firefly>,
    motes: Vec<Mote>,
    dust: Vec<Dust>,
    sparks: Vec<Spark>,
    rings: Vec<Ring>,
    texts: Vec<FloatingText>,
    rng: u64,
}

/// Global wind strength (0..~1), shared visually by fireflies, motes and the scarf.
pub fn wind_strength(time: f32) -> f32 {
    (0.62 + 0.30 * (time * 0.21).sin() + 0.13 * (time * 0.63 + 1.3).sin()).clamp(0.18, 1.1)
}

fn range(rng: &mut u64, lo: f32, hi: f32) -> f32 {
    lo + (hi - lo) * rand_unit(rng)
}

fn unit(rng: &mut u64) -> f32 {
    rand_unit(rng)
}

impl Particles {
    pub fn new() -> Self {
        let mut rng = 0x1234_5678_9ABC_DEF0u64;
        let mut fireflies = Vec::with_capacity(FIREFLY_COUNT);
        for _ in 0..FIREFLY_COUNT {
            fireflies.push(Firefly {
                x_norm: rand_unit(&mut rng),
                y_norm: rand_unit(&mut rng),
                phase: rand_unit(&mut rng) * std::f32::consts::TAU,
                speed: 1.3 + rand_unit(&mut rng) * 2.1,
                size: 1.35 + rand_unit(&mut rng) * 1.55,
                parallax: 0.08 + rand_unit(&mut rng) * 0.22,
                drift: 0.55 + rand_unit(&mut rng) * 1.05,
                greenish: rand_unit(&mut rng) < 0.28,
            });
        }
        let mut motes = Vec::with_capacity(MOTE_COUNT);
        for _ in 0..MOTE_COUNT {
            motes.push(Mote {
                x_norm: rand_unit(&mut rng),
                y_norm: rand_unit(&mut rng),
                phase: rand_unit(&mut rng) * std::f32::consts::TAU,
                size: 0.8 + rand_unit(&mut rng) * 1.4,
                speed: 0.5 + rand_unit(&mut rng) * 0.9,
            });
        }
        Self {
            fireflies,
            motes,
            dust: Vec::new(),
            sparks: Vec::new(),
            rings: Vec::new(),
            texts: Vec::new(),
            rng,
        }
    }

    /// Drifts the screen-space fireflies and dust motes. Cheap enough to run every frame.
    pub fn update_ambient(
        &mut self,
        dt: f32,
        time: f32,
        view_w: f32,
        view_h: f32,
        _cam_x: f32,
    ) {
        let wind = wind_strength(time);
        let span = (view_w + 160.0).max(320.0);
        for f in &mut self.fireflies {
            let speed = (8.0 + 24.0 * wind) * f.drift;
            f.x_norm -= speed * dt / span;
            if f.x_norm < -0.01 {
                f.x_norm += 1.02;
                // New vertical lane when wrapping around.
                f.y_norm = (f.y_norm * 1.73 + 0.37).fract();
            }
            // Keep vertical lanes mostly above the terrain / HUD baseline.
            let _ = view_h;
        }
        for m in &mut self.motes {
            let speed = (5.0 + 15.0 * wind) * m.speed;
            m.x_norm -= speed * dt / span;
            m.y_norm -= (2.5 + 4.0 * wind) * dt / 620.0;
            if m.x_norm < -0.01 {
                m.x_norm += 1.02;
                m.y_norm = (m.y_norm * 0.71 + 0.29).fract();
            }
            if m.y_norm < 0.02 {
                m.y_norm += 0.96;
            }
        }
    }

    /// Clears transient world effects when starting a new run or returning to the menu.
    pub fn clear_transients(&mut self) {
        self.dust.clear();
        self.sparks.clear();
        self.rings.clear();
        self.texts.clear();
    }

    pub fn update_world(&mut self, dt: f32) {
        for d in &mut self.dust {
            d.life -= dt;
            d.vel.x *= (1.0 - 2.2 * dt).max(0.0);
            d.vel.y += 26.0 * dt;
            d.pos += d.vel * dt;
        }
        self.dust.retain(|d| d.life > 0.0);

        for s in &mut self.sparks {
            s.life -= dt;
            let damp = (1.0 - s.drag * dt).max(0.0);
            s.vel.x *= damp;
            s.vel.y = s.vel.y * damp + s.gravity * dt;
            s.pos += s.vel * dt;
        }
        self.sparks.retain(|s| s.life > 0.0);

        for r in &mut self.rings {
            r.life -= dt;
        }
        self.rings.retain(|r| r.life > 0.0);

        for t in &mut self.texts {
            t.life -= dt;
        }
        self.texts.retain(|t| t.life > 0.0);
    }

    pub fn spawn_land_dust(&mut self, pos: Vec2, strength: f32) {
        let rng = &mut self.rng;
        let count = (7.0 + strength * 7.0).clamp(6.0, 14.0) as usize;
        for _ in 125..(125 + count) {
            let angle = range(rng, 0.18, 0.95);
            let speed = range(rng, 35.0, 150.0) * (0.65 + strength * 0.5);
            let dir = if unit(rng) < 0.72 { -1.0 } else { 1.0 };
            let color = Color::new(
                DUST_COLOR.r + range(rng, -0.05, 0.05),
                DUST_COLOR.g + range(rng, -0.05, 0.05),
                DUST_COLOR.b + range(rng, -0.05, 0.05),
                1.0,
            );
            let life = range(rng, 0.34, 0.62);
            self.dust.push(Dust {
                pos: pos + vec2(range(rng, -9.0, 9.0), range(rng, -4.0, 0.0)),
                vel: vec2(dir * angle.cos() * speed, -angle.sin() * speed * 0.72),
                life,
                max_life: life,
                radius: range(rng, 3.2, 7.2) * (0.8 + strength * 0.35),
                color,
            });
        }
        if self.dust.len() > 220 {
            let excess = self.dust.len() - 220;
            self.dust.drain(0..excess);
        }
    }

    pub fn spawn_jump_dust(&mut self, pos: Vec2) {
        let rng = &mut self.rng;
        for _ in 0..5 {
            let dir = if unit(rng) < 0.75 { -1.0 } else { 1.0 };
            let life = range(rng, 0.26, 0.42);
            self.dust.push(Dust {
                pos: pos + vec2(range(rng, -7.0, 7.0), -2.0),
                vel: vec2(dir * range(rng, 20.0, 80.0), -range(rng, 15.0, 48.0)),
                life,
                max_life: life,
                radius: range(rng, 2.2, 4.6),
                color: DUST_COLOR,
            });
        }
    }

    pub fn spawn_ring(&mut self, pos: Vec2, start_radius: f32, max_radius: f32, life: f32, color: Color) {
        self.rings.push(Ring {
            pos,
            radius: start_radius,
            max_radius,
            life,
            max_life: life,
            color,
            thickness: 2.2,
        });
        if self.rings.len() > 28 {
            self.rings.remove(0);
        }
    }

    pub fn spawn_double_jump(&mut self, pos: Vec2) {
        self.spawn_ring(pos + vec2(0.0, -6.0), 8.0, 46.0, 0.30, Color::new(1.0, 0.86, 0.62, 0.8));
        let rng = &mut self.rng;
        for i in 0..8 {
            let a = (i as f32 / 8.0) * std::f32::consts::TAU + 0.3;
            let dir = vec2(a.cos(), a.sin() * 0.55 + 0.25);
            let life = range(rng, 0.24, 0.38);
            self.sparks.push(Spark {
                pos: pos + vec2(0.0, -4.0),
                vel: dir * range(rng, 45.0, 115.0),
                life,
                max_life: life,
                size: range(rng, 1.4, 2.5),
                color: WARM_GOLD,
                gravity: 60.0,
                drag: 1.2,
            });
        }
    }

    pub fn spawn_dash_burst(&mut self, center: Vec2) {
        self.spawn_ring(center, 16.0, 68.0, 0.34, Color::new(1.0, 0.64, 0.36, 0.85));
        self.spawn_ring(center, 6.0, 42.0, 0.24, Color::new(1.0, 0.92, 0.72, 0.9));
        let rng = &mut self.rng;
        for _ in 0..16 {
            let life = range(rng, 0.18, 0.42);
            self.sparks.push(Spark {
                pos: center + vec2(range(rng, -16.0, 14.0), range(rng, -20.0, 20.0)),
                vel: vec2(-range(rng, 110.0, 360.0), range(rng, -75.0, 65.0)),
                life,
                max_life: life,
                size: range(rng, 1.6, 3.4),
                color: if unit(rng) < 0.35 { WARM_CREAM } else { WARM_GOLD },
                gravity: -20.0,
                drag: 2.6,
            });
        }
    }

    pub fn spawn_lantern_burst(&mut self, pos: Vec2, strong: bool) {
        let count = if strong { 20 } else { 12 };
        self.spawn_ring(pos, 6.0, if strong { 58.0 } else { 38.0 }, 0.34, Color::new(1.0, 0.82, 0.5, 0.85));
        let rng = &mut self.rng;
        for i in 0..count {
            let a = (i as f32 / count as f32) * std::f32::consts::TAU + range(rng, -0.2, 0.2);
            let speed = range(rng, 55.0, if strong { 225.0 } else { 155.0 });
            let life = range(rng, 0.32, 0.62);
            let color = match i % 4 {
                0 => WARM_CREAM,
                1 => WARM_GOLD,
                2 => CORAL,
                _ => MINT_GOLD,
            };
            self.sparks.push(Spark {
                pos,
                vel: vec2(a.cos(), a.sin()) * speed,
                life,
                max_life: life,
                size: range(rng, 1.6, 3.1),
                color,
                gravity: 120.0,
                drag: 1.8,
            });
        }
    }

    pub fn spawn_rock_burst(&mut self, pos: Vec2, height: f32) {
        self.spawn_ring(pos + vec2(0.0, -height * 0.45), 8.0, 56.0, 0.28, Color::new(1.0, 0.68, 0.42, 0.8));
        let rng = &mut self.rng;
        for i in 0..14 {
            let a = -std::f32::consts::FRAC_PI_2 + range(rng, -1.25, 1.25);
            let speed = range(rng, 110.0, 310.0);
            let life = range(rng, 0.35, 0.68);
            let rock = i % 3 == 0;
            self.sparks.push(Spark {
                pos: pos + vec2(range(rng, -10.0, 10.0), -height * range(rng, 0.15, 0.85)),
                vel: vec2(a.cos(), a.sin()) * speed + vec2(70.0, 0.0),
                life,
                max_life: life,
                size: if rock { range(rng, 2.8, 5.0) } else { range(rng, 1.4, 2.6) },
                color: if rock {
                    Color::new(0.30, 0.32, 0.50, 1.0)
                } else if i % 2 == 0 {
                    WARM_GOLD
                } else {
                    CORAL
                },
                gravity: 720.0,
                drag: 0.5,
            });
        }
    }

    pub fn spawn_surge_burst(&mut self, pos: Vec2) {
        self.spawn_ring(pos, 20.0, 120.0, 0.55, Color::new(1.0, 0.76, 0.42, 0.8));
        let rng = &mut self.rng;
        for i in 0..18 {
            let a = (i as f32 / 18.0) * std::f32::consts::TAU;
            let life = range(rng, 0.35, 0.7);
            self.sparks.push(Spark {
                pos: pos + vec2(a.cos() * 14.0, a.sin() * 18.0),
                vel: vec2(a.cos(), a.sin() - 0.25) * range(rng, 80.0, 230.0),
                life,
                max_life: life,
                size: range(rng, 1.8, 3.4),
                color: if i % 3 == 0 { CORAL } else { WARM_GOLD },
                gravity: -60.0,
                drag: 1.5,
            });
        }
    }

    pub fn spawn_death_burst(&mut self, pos: Vec2, _fallback: bool) {
        self.spawn_ring(pos, 10.0, 96.0, 0.48, Color::new(1.0, 0.58, 0.4, 0.85));
        let rng = &mut self.rng;
        for i in 0..30 {
            let a = (i as f32 / 30.0) * std::f32::consts::TAU + range(rng, -0.1, 0.1);
            let speed = range(rng, 80.0, 330.0);
            let life = range(rng, 0.42, 0.85);
            let color = match i % 5 {
                0 => WARM_CREAM,
                1 => CORAL,
                2 => WARM_GOLD,
                3 => MINT_GOLD,
                _ => Color::new(0.72, 0.62, 0.92, 1.0),
            };
            self.sparks.push(Spark {
                pos,
                vel: vec2(a.cos(), a.sin()) * speed + vec2(0.0, -45.0),
                life,
                max_life: life,
                size: range(rng, 1.8, 3.8),
                color,
                gravity: 380.0,
                drag: 1.0,
            });
        }
    }

    pub fn spawn_spark_trail(&mut self, pos: Vec2) {
        let rng = &mut self.rng;
        let life = range(rng, 0.2, 0.38);
        self.sparks.push(Spark {
            pos: pos + vec2(range(rng, -8.0, 8.0), range(rng, -4.0, 4.0)),
            vel: vec2(-range(rng, 40.0, 120.0), range(rng, -45.0, 20.0)),
            life,
            max_life: life,
            size: range(rng, 1.2, 2.2),
            color: WARM_GOLD,
            gravity: -25.0,
            drag: 1.4,
        });
    }

    pub fn spawn_text(&mut self, pos: Vec2, text: impl Into<String>, color: Color, size: f32) {
        self.texts.push(FloatingText {
            pos,
            text: text.into(),
            life: 0.9,
            max_life: 0.9,
            color,
            size,
        });
        if self.texts.len() > 18 {
            self.texts.remove(0);
        }
    }

    /// World-space particles (dust, rings, sparks, score popups).
    pub fn draw_world(&self, view: &Viewport, cam: Vec2) {
        let to_screen = |p: Vec2| vec2(p.x - cam.x, p.y - cam.y);

        for r in &self.rings {
            let t = 1.0 - (r.life / r.max_life).clamp(0.0, 1.0);
            let eased = 1.0 - (1.0 - t) * (1.0 - t);
            let radius = r.radius + (r.max_radius - r.radius) * eased;
            let alpha = (1.0 - t).powf(1.4) * r.color.a;
            let p = to_screen(r.pos);
            if p.x > -radius - 20.0 && p.x < view.width + radius + 20.0 {
                draw_circle_lines(p.x, p.y, radius, r.thickness * (1.0 - t * 0.5), with_alpha(r.color, alpha));
            }
        }

        for d in &self.dust {
            let p = to_screen(d.pos);
            if p.x < -30.0 || p.x > view.width + 30.0 {
                continue;
            }
            let k = (d.life / d.max_life).clamp(0.0, 1.0);
            let radius = d.radius * (1.0 + (1.0 - k) * 0.95);
            let alpha = k.powf(1.15) * 0.48;
            draw_circle(p.x, p.y, radius, with_alpha(d.color, alpha));
            draw_circle(p.x - radius * 0.15, p.y - radius * 0.1, radius * 0.55, with_alpha(d.color, alpha * 0.7));
        }

        for s in &self.sparks {
            let p = to_screen(s.pos);
            if p.x < -30.0 || p.x > view.width + 30.0 || p.y < -30.0 || p.y > view.height + 30.0 {
                continue;
            }
            let k = (s.life / s.max_life).clamp(0.0, 1.0);
            let alpha = if k > 0.25 { 1.0 } else { (k / 0.25).clamp(0.0, 1.0) };
            let speed = s.vel.length();
            if speed > 90.0 {
                let tail = p - s.vel * 0.020;
                draw_line(p.x, p.y, tail.x, tail.y, s.size * 1.15, with_alpha(s.color, 0.45 * alpha));
            }
            draw_circle(p.x, p.y, s.size * 2.1, with_alpha(s.color, 0.11 * alpha));
            draw_circle(p.x, p.y, s.size, with_alpha(s.color, 0.95 * alpha));
        }

        for t in &self.texts {
            let k = (t.life / t.max_life).clamp(0.0, 1.0);
            let p = to_screen(t.pos);
            let alpha = if k > 0.35 { 1.0 } else { (k / 0.35).clamp(0.0, 1.0) };
            let y = p.y - (1.0 - k) * 34.0;
            draw_display_centered(
                &t.text,
                p.x,
                y,
                t.size,
                with_alpha(t.color, alpha),
                t.size * 0.11,
            );
        }
    }

    pub fn draw_motes(&self, view: &Viewport, time: f32) {
        let span = view.width + 160.0;
        let base_h = view.height.min(760.0);
        let wind_tilt = (time * 0.25).sin() * 0.6;
        for m in &self.motes {
            let x = m.x_norm * span - 80.0;
            let y = 24.0 + m.y_norm * (base_h - 48.0);
            let pulse = 0.5 + 0.5 * (time * m.speed * 1.7 + m.phase).sin();
            let alpha = 0.10 + 0.20 * pulse;
            let dx = -wind_tilt * 10.0;
            draw_circle(x, y, m.size, Color::new(1.0, 0.86, 0.66, alpha));
            draw_line(x, y, x - dx, y + 2.5, m.size * 0.8, Color::new(1.0, 0.86, 0.66, alpha * 0.45));
        }
    }

    pub fn draw_fireflies(&self, view: &Viewport, time: f32, cam_x: f32, phase: f32) {
        let span = view.width + 160.0;
        let usable_h = (view.height * 0.82).max(360.0);
        let night = ((1.0 - (phase * std::f32::consts::TAU).cos()) * 0.5).powf(2.0);
        let visibility = 0.62 + 0.38 * night;

        for f in &self.fireflies {
            let raw_x = f.x_norm * span;
            let shifted = (raw_x - cam_x * f.parallax).rem_euclid(span);
            let x = shifted - 80.0;
            let sway = (time * 0.55 * f.speed + f.phase).sin() * 13.0;
            let lift = (time * 0.37 * f.speed + f.phase * 1.7).sin() * 9.0;
            let y = 44.0 + f.y_norm * usable_h + sway + lift;
            if y > view.height * 0.92 {
                continue;
            }
            let flicker = 0.58 + 0.42 * (time * f.speed * 1.9 + f.phase).sin();
            let pulse = (0.55 + 0.45 * (time * 1.6 + f.phase * 2.1).sin()).clamp(0.0, 1.0);
            let alpha = (0.35 + 0.65 * flicker) * visibility;
            let core = if f.greenish { MINT_GOLD } else { Color::new(1.0, 0.89, 0.56, 1.0) };
            let halo = if f.greenish {
                Color::new(0.72, 0.95, 0.45, 1.0)
            } else {
                Color::new(1.0, 0.68, 0.28, 1.0)
            };
            let r = f.size * (0.86 + 0.24 * pulse);
            // Soft optical glow using layered translucent discs.
            draw_circle(x, y, r * 5.4, with_alpha(halo, 0.038 * alpha));
            draw_circle(x, y, r * 3.0, with_alpha(halo, 0.085 * alpha));
            draw_circle(x, y, r * 1.7, with_alpha(halo, 0.18 * alpha));
            draw_circle(x, y, r, with_alpha(core, 0.94 * alpha));
            if pulse > 0.72 {
                draw_circle(x - r * 0.25, y - r * 0.25, r * 0.42, Color::new(1.0, 1.0, 0.9, 0.75 * alpha));
            }
        }
    }
}

/// Simple hash-based random unit so ambient particles need no external RNG crate.
fn rand_unit(state: &mut u64) -> f32 {
    let mut z = *state;
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    *state = z;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    ((z >> 40) as u32 as f32) / 16_777_216.0
}

#[inline]
fn with_alpha(c: Color, alpha: f32) -> Color {
    Color::new(c.r, c.g, c.b, c.a * alpha.clamp(0.0, 1.0))
}
