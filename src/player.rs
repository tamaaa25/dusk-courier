//! Courier physics, jump/double-jump/dash state machine and verlet scarf simulation.

use macroquad::prelude::*;

use crate::terrain::Terrain;

pub const GRAVITY: f32 = 2150.0;
pub const JUMP_VELOCITY: f32 = 735.0;
pub const DOUBLE_JUMP_VELOCITY: f32 = 668.0;
pub const JUMP_CUT_VELOCITY: f32 = -285.0;
pub const MAX_FALL_SPEED: f32 = 1380.0;
pub const COYOTE_TIME: f32 = 0.10;
pub const JUMP_BUFFER_TIME: f32 = 0.13;
pub const DASH_TIME: f32 = 0.23;
pub const DASH_COOLDOWN: f32 = 0.72;
pub const DASH_MULT: f32 = 2.2;
pub const DASH_ADD: f32 = 145.0;

#[derive(Clone, Copy, Default)]
pub struct PlayerInput {
    pub jump_pressed: bool,
    pub jump_held: bool,
    pub dash_pressed: bool,
}

#[derive(Clone, Copy, Default)]
pub struct PlayerEvents {
    pub jumped: bool,
    pub double_jumped: bool,
    pub dashed: bool,
    pub dash_ended: bool,
    /// Vertical impact speed when landing this frame.
    pub landed: Option<f32>,
    /// True when the courier runs face-first into a cliff wall after missing a gap.
    pub hit_wall: bool,
}

#[derive(Clone, Copy)]
pub struct Ghost {
    pub pos: Vec2,
    pub lean: f32,
    pub life: f32,
    pub max_life: f32,
}

const SCARF_POINTS: usize = 14;
const SCARF_SEGMENT: f32 = 4.5;

#[derive(Clone, Copy)]
pub struct ScarfPoint {
    pub pos: Vec2,
    pub prev: Vec2,
}

pub struct Scarf {
    pub points: [ScarfPoint; SCARF_POINTS],
    initialized: bool,
}

impl Scarf {
    fn new() -> Self {
        let origin = vec2(-100.0, -100.0);
        Self {
            points: [ScarfPoint {
                pos: origin,
                prev: origin,
            }; SCARF_POINTS],
            initialized: false,
        }
    }

    fn reset(&mut self, anchor: Vec2) {
        for (i, p) in self.points.iter_mut().enumerate() {
            let pos = anchor + vec2(-(i as f32) * SCARF_SEGMENT, (i as f32) * 0.7);
            p.pos = pos;
            p.prev = pos - vec2(0.4, 0.0);
        }
        self.initialized = true;
    }

    /// Verlet integration with distance constraints and a gentle wind field.
    /// `wind` is roughly 0.45 at rest and up to ~1.3 during a dash.
    pub fn update(&mut self, dt: f32, time: f32, anchor: Vec2, wind: f32, terrain: Option<&Terrain>) {
        if !self.initialized {
            self.reset(anchor);
        }
        let dt = dt.clamp(0.0, 1.0 / 30.0);
        if dt <= 0.0 {
            self.points[0].pos = anchor;
            self.points[0].prev = anchor;
            return;
        }

        let substeps = 2;
        let h = dt / substeps as f32;

        for _ in 0..substeps {
            // Integrate every point except the anchored neck point.
            for i in 1..SCARF_POINTS {
                let p = &mut self.points[i];
                let velocity = (p.pos - p.prev) * 0.962;
                p.prev = p.pos;

                let fi = i as f32;
                let wave = (time * 4.6 - fi * 0.56).sin();
                let flutter = (time * 7.8 - fi * 0.92).sin();
                let gust = 0.82 + 0.18 * wave;

                let wind_x = -(250.0 + 960.0 * wind) * gust - 170.0 * flutter * (fi / 14.0);
                let wind_y = 145.0 * wave + 55.0 * flutter;
                let acceleration = vec2(wind_x, 205.0 + wind_y);

                p.pos += velocity + acceleration * (h * h);
            }

            self.points[0].pos = anchor;
            self.points[0].prev = anchor;

            for _ in 0..5 {
                for i in 1..SCARF_POINTS {
                    let delta = self.points[i].pos - self.points[i - 1].pos;
                    let dist = delta.length();
                    if dist < 0.0001 {
                        continue;
                    }
                    let error = dist - SCARF_SEGMENT;
                    let correction = delta / dist * error;
                    if i == 1 {
                        self.points[i].pos -= correction;
                    } else {
                        self.points[i - 1].pos += correction * 0.28;
                        self.points[i].pos -= correction * 0.72;
                    }
                }
                self.points[0].pos = anchor;
                self.points[0].prev = anchor;
            }
        }

        // Keep the cloth above the ground when there is terrain underneath it.
        if let Some(terrain) = terrain {
            for p in self.points.iter_mut().skip(1) {
                if let Some(gy) = terrain.height_at(p.pos.x) {
                    let floor = gy - 2.0;
                    if p.pos.y > floor {
                        p.pos.y = floor;
                    }
                }
            }
        }
    }
}

pub struct Player {
    /// Feet centre in world coordinates.
    pub pos: Vec2,
    pub vel: Vec2,
    pub grounded: bool,
    pub jumps_used: u8,
    pub max_jumps: u8,
    pub jump_buffer: f32,
    pub coyote: f32,
    pub dash_timer: f32,
    pub dash_cooldown: f32,
    pub invuln: f32,
    pub air_dash_available: bool,
    pub run_speed: f32,
    pub run_phase: f32,
    pub anim_time: f32,
    pub alive: bool,
    pub bob: f32,
    pub lean: f32,
    pub surge_blend: f32,
    pub ghosts: Vec<Ghost>,
    pub scarf: Scarf,
    ghost_timer: f32,
}

impl Player {
    pub fn new(pos: Vec2, start_speed: f32) -> Self {
        let mut player = Self {
            pos,
            vel: vec2(start_speed, 0.0),
            grounded: true,
            jumps_used: 0,
            max_jumps: 2,
            jump_buffer: 0.0,
            coyote: COYOTE_TIME,
            dash_timer: 0.0,
            dash_cooldown: 0.0,
            invuln: 0.0,
            air_dash_available: true,
            run_speed: start_speed,
            run_phase: 0.0,
            anim_time: 0.0,
            alive: true,
            bob: 0.0,
            lean: 0.16,
            surge_blend: 0.0,
            ghosts: Vec::new(),
            scarf: Scarf::new(),
            ghost_timer: 0.0,
        };
        player.scarf.reset(player.shoulder());
        player
    }

    /// Resets all transient state for a fresh run.
    pub fn reset_run(&mut self, pos: Vec2, start_speed: f32) {
        self.pos = pos;
        self.vel = vec2(start_speed, 0.0);
        self.grounded = true;
        self.jumps_used = 0;
        self.jump_buffer = 0.0;
        self.coyote = COYOTE_TIME;
        self.dash_timer = 0.0;
        self.dash_cooldown = 0.0;
        self.invuln = 0.0;
        self.air_dash_available = true;
        self.run_speed = start_speed;
        self.run_phase = 0.0;
        self.anim_time = 0.0;
        self.alive = true;
        self.bob = 0.0;
        self.lean = 0.16;
        self.surge_blend = 0.0;
        self.ghosts.clear();
        self.ghost_timer = 0.0;
        self.scarf.initialized = false;
        self.scarf.reset(self.shoulder());
    }

    /// Puts the courier in a calm, standing pose for the living menu backdrop.
    pub fn reset_idle(&mut self, pos: Vec2) {
        self.reset_run(pos, 0.0);
        self.lean = 0.03;
    }

    #[inline]
    pub fn is_dashing(&self) -> bool {
        self.dash_timer > 0.0
    }

    #[inline]
    pub fn is_invulnerable(&self) -> bool {
        self.dash_timer > 0.0 || self.invuln > 0.0
    }

    /// Centre of the courier's body in world space (used for pickups and UI anchoring).
    #[inline]
    pub fn body_center(&self) -> Vec2 {
        self.pos + vec2(self.lean.sin() * 6.0, -32.0 + self.bob)
    }

    /// Hip joint for renderer + scarf anchoring.
    #[inline]
    pub fn hip(&self) -> Vec2 {
        self.pos + vec2(0.0, -21.0 + self.bob)
    }

    /// Shoulder joint, where the scarf is attached.
    #[inline]
    pub fn shoulder(&self) -> Vec2 {
        let hip = self.hip();
        hip + vec2(self.lean.sin() * 24.0, -self.lean.cos() * 24.0)
    }

    #[inline]
    pub fn head_center(&self) -> Vec2 {
        let shoulder = self.shoulder();
        shoulder + vec2(self.lean.sin() * 10.0, -self.lean.cos() * 10.0)
    }

    fn update_ghosts(&mut self, dt: f32) {
        for g in &mut self.ghosts {
            g.life -= dt;
        }
        self.ghosts.retain(|g| g.life > 0.0);
    }

    fn update_pose(&mut self, dt: f32, target_lean: f32, target_bob: f32) {
        let k = 1.0 - (-dt * 14.0).exp();
        self.lean += (target_lean - self.lean) * k;
        self.bob += (target_bob - self.bob) * k;
    }

    fn land(&mut self, gy: f32, impact: f32) -> f32 {
        self.pos.y = gy;
        self.vel.y = 0.0;
        self.grounded = true;
        self.jumps_used = 0;
        self.air_dash_available = true;
        self.coyote = COYOTE_TIME;
        self.ghost_timer = 0.0;
        impact
    }

    /// Advances physics. `target_speed` grows with distance and momentum.
    pub fn update(
        &mut self,
        dt: f32,
        terrain: &Terrain,
        input: PlayerInput,
        target_speed: f32,
        surge: bool,
    ) -> PlayerEvents {
        let mut ev = PlayerEvents::default();
        if !self.alive {
            return ev;
        }

        self.anim_time += dt;
        self.update_ghosts(dt);

        // Timers.
        if self.dash_timer > 0.0 {
            self.dash_timer -= dt;
            if self.dash_timer <= 0.0 {
                self.dash_timer = 0.0;
                ev.dash_ended = true;
            }
        }
        self.dash_cooldown = (self.dash_cooldown - dt).max(0.0);
        self.invuln = (self.invuln - dt).max(0.0);
        if self.grounded {
            self.coyote = COYOTE_TIME;
        } else {
            self.coyote = (self.coyote - dt).max(0.0);
        }

        if input.jump_pressed {
            self.jump_buffer = JUMP_BUFFER_TIME;
        } else {
            self.jump_buffer = (self.jump_buffer - dt).max(0.0);
        }

        // Dash start.
        let can_dash = self.dash_cooldown <= 0.0
            && self.dash_timer <= 0.0
            && (self.grounded || self.coyote > 0.0 || self.air_dash_available);
        let mut just_dashed = false;
        if input.dash_pressed && can_dash {
            self.dash_timer = DASH_TIME;
            self.dash_cooldown = DASH_COOLDOWN;
            self.invuln = DASH_TIME + 0.06;
            self.ghost_timer = 0.0;
            if !self.grounded {
                self.air_dash_available = false;
            }
            self.jump_buffer = 0.0;
            just_dashed = true;
            ev.dashed = true;
        }

        // Jumps (ground/coyote jump + one air jump).
        let mut jumped_now = false;
        if !just_dashed && self.jump_buffer > 0.0 {
            if self.grounded || self.coyote > 0.0 {
                self.vel.y = -JUMP_VELOCITY;
                self.grounded = false;
                self.coyote = 0.0;
                self.jumps_used = 1;
                self.jump_buffer = 0.0;
                jumped_now = true;
                ev.jumped = true;
            } else if self.jumps_used < self.max_jumps {
                self.vel.y = -DOUBLE_JUMP_VELOCITY;
                self.jumps_used = self.max_jumps;
                self.jump_buffer = 0.0;
                jumped_now = true;
                ev.double_jumped = true;
            }
        }

        // Smooth auto-run speed toward the current target.
        let accel = if self.grounded { 520.0 } else { 260.0 };
        let max_delta = accel * dt;
        self.run_speed += (target_speed - self.run_speed).clamp(-max_delta, max_delta);

        let dashing = self.dash_timer > 0.0;
        let prev_y = self.pos.y;

        if dashing {
            // Horizontal burst with zero gravity. The dash is invulnerable and can glide
            // over short gaps before gravity resumes.
            let dash_speed = self.run_speed * DASH_MULT + DASH_ADD;
            self.vel.x = dash_speed;
            self.vel.y = 0.0;
            self.pos.x += dash_speed * dt;

            if let Some(gy) = terrain.height_at(self.pos.x) {
                if self.pos.y >= gy - 8.0 {
                    self.pos.y = gy;
                    if !self.grounded {
                        self.grounded = true;
                        self.jumps_used = 0;
                        self.air_dash_available = true;
                    }
                    self.coyote = COYOTE_TIME;
                } else {
                    self.grounded = false;
                }
            } else if self.grounded {
                self.grounded = false;
                self.jumps_used = self.jumps_used.max(1);
                self.coyote = 0.0;
            }

            self.ghost_timer -= dt;
            if self.ghost_timer <= 0.0 {
                self.ghosts.push(Ghost {
                    pos: self.pos,
                    lean: self.lean,
                    life: 0.26,
                    max_life: 0.26,
                });
                self.ghost_timer = 0.034;
            }
            self.run_phase += dash_speed * dt * 0.020;
        } else {
            self.vel.x = self.run_speed;
            self.pos.x += self.run_speed * dt;

            if self.grounded && !jumped_now {
                if let Some(gy) = terrain.height_at(self.pos.x) {
                    self.pos.y = gy;
                    self.vel.y = 0.0;
                } else {
                    // Ran off a ledge: begin falling, but keep a short coyote window.
                    self.grounded = false;
                    self.coyote = COYOTE_TIME;
                    self.jumps_used = self.jumps_used.max(1);
                    self.vel.y = 0.0;
                    self.vel.y += GRAVITY * dt;
                    self.pos.y += self.vel.y * dt;
                }
            } else {
                self.grounded = false;
                // Variable jump height: releasing early caps upward speed.
                if !input.jump_held && self.vel.y < JUMP_CUT_VELOCITY {
                    self.vel.y = JUMP_CUT_VELOCITY;
                }
                self.vel.y = (self.vel.y + GRAVITY * dt).min(MAX_FALL_SPEED);
                self.pos.y += self.vel.y * dt;

                if self.vel.y >= 0.0 {
                    if let Some(gy) = terrain.height_at(self.pos.x) {
                        if self.pos.y >= gy {
                            if prev_y <= gy + 26.0 {
                                let impact = self.vel.y;
                                self.land(gy, impact);
                                ev.landed = Some(impact);
                            } else {
                                // Deep below the lip of the next landmass: hit the cliff wall.
                                ev.hit_wall = true;
                            }
                        }
                    }
                }
            }

            self.run_phase += self.vel.x * dt * if self.grounded { 0.047 } else { 0.014 };
        }

        // Pose targets drive both rendering and scarf anchoring.
        let target_lean = if dashing {
            0.92
        } else if !self.grounded {
            if self.vel.y < -40.0 {
                0.20
            } else {
                0.08
            }
        } else {
            0.18
        };
        let target_bob = if dashing {
            7.0
        } else if !self.grounded {
            0.0
        } else {
            -(self.run_phase * 2.0).sin().abs() * 2.2
        };
        self.update_pose(dt, target_lean, target_bob);

        let surge_target = if surge { 1.0 } else { 0.0 };
        self.surge_blend += (surge_target - self.surge_blend) * (1.0 - (-dt * 4.0).exp());

        let wind = 0.44
            + 0.16 * self.surge_blend
            + if dashing { 0.78 } else { 0.0 }
            + if self.grounded { 0.0 } else { 0.08 };
        self.scarf
            .update(dt, self.anim_time, self.shoulder(), wind, Some(terrain));

        ev
    }

    /// Idle menu animation: breathing, a softly waving scarf and no physics.
    pub fn update_idle(&mut self, dt: f32, terrain: &Terrain) {
        self.anim_time += dt;
        self.update_ghosts(dt);
        self.vel = Vec2::ZERO;
        self.run_phase = 0.0;
        self.grounded = true;
        self.dash_timer = 0.0;
        self.invuln = 0.0;
        if let Some(gy) = terrain.height_at(self.pos.x) {
            self.pos.y = gy;
        }
        let breathe = (self.anim_time * 1.7).sin();
        self.update_pose(dt, 0.035, breathe * 0.7);
        let wind = 0.48 + 0.05 * (self.anim_time * 0.55).sin();
        self.scarf
            .update(dt, self.anim_time, self.shoulder(), wind, Some(terrain));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn double_jump_and_dash_only_once_in_air() {
        let terrain = Terrain::new(560.0, 1);
        let mut player = Player::new(vec2(300.0, 560.0), 340.0);
        let press_jump = PlayerInput {
            jump_pressed: true,
            jump_held: true,
            dash_pressed: false,
        };
        let ev = player.update(1.0 / 60.0, &terrain, press_jump, 340.0, false);
        assert!(ev.jumped);
        assert!(!player.grounded);
        let ev2 = player.update(1.0 / 60.0, &terrain, press_jump, 340.0, false);
        assert!(ev2.double_jumped);
        let ev3 = player.update(1.0 / 60.0, &terrain, press_jump, 340.0, false);
        assert!(!ev3.double_jumped && !ev3.jumped);

        let dash = PlayerInput {
            dash_pressed: true,
            ..Default::default()
        };
        let ev4 = player.update(1.0 / 60.0, &terrain, dash, 340.0, false);
        assert!(ev4.dashed);
        // Finish dash, then try a second air dash: it must be denied until landing.
        for _ in 0..20 {
            player.update(1.0 / 60.0, &terrain, PlayerInput::default(), 340.0, false);
        }
        player.dash_cooldown = 0.0;
        let ev5 = player.update(1.0 / 60.0, &terrain, dash, 340.0, false);
        assert!(!ev5.dashed);
    }

    #[test]
    fn variable_jump_cut_reduces_height() {
        let terrain = Terrain::new(560.0, 1);
        let mut full = Player::new(vec2(300.0, 560.0), 340.0);
        let mut short = Player::new(vec2(300.0, 560.0), 340.0);
        let held = PlayerInput {
            jump_pressed: true,
            jump_held: true,
            dash_pressed: false,
        };
        let mut min_full = 560.0f32;
        let mut min_short = 560.0f32;
        for i in 0..40 {
            full.update(1.0 / 60.0, &terrain, held, 340.0, false);
            min_full = min_full.min(full.pos.y);
            let input = if i == 0 {
                held
            } else {
                PlayerInput::default()
            };
            short.update(1.0 / 60.0, &terrain, input, 340.0, false);
            min_short = min_short.min(short.pos.y);
        }
        assert!(min_full < min_short - 20.0);
    }
}
