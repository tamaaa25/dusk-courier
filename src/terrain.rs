//! Procedural terrain: rolling ground pieces separated by chasms, sharp rocks and lantern trails.

use std::f32::consts::PI;

pub const STEP: f32 = 28.0;
const INITIAL_START: f32 = -840.0;
const INITIAL_STEPS: usize = 110;
const MIN_GROUND_Y: f32 = 444.0;
const MAX_GROUND_Y: f32 = 608.0;

/// Small deterministic xorshift RNG so runs stay reproducible from a seed.
#[derive(Clone)]
pub struct Rng {
    state: u64,
}

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self {
            state: seed.max(1),
        }
    }

    #[inline]
    pub fn next_u32(&mut self) -> u32 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.state = x;
        (x >> 32) as u32
    }

    #[inline]
    pub fn unit(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 / 16_777_216.0
    }

    #[inline]
    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.unit()
    }

    #[inline]
    pub fn chance(&mut self, probability: f32) -> bool {
        self.unit() < probability
    }
}

#[derive(Clone)]
pub struct GroundPiece {
    pub x: f32,
    pub step: f32,
    /// Top surface heights (world y) for each sample. The last sample sits at `end_x()`.
    pub heights: Vec<f32>,
    pub seed: u32,
}

impl GroundPiece {
    #[inline]
    pub fn end_x(&self) -> f32 {
        self.x + self.step * (self.heights.len().saturating_sub(1)) as f32
    }

    #[inline]
    pub fn contains(&self, x: f32) -> bool {
        x >= self.x && x <= self.end_x()
    }

    /// Linear interpolation of the surface height at a world x.
    pub fn height_at(&self, x: f32) -> Option<f32> {
        if !self.contains(x) || self.heights.len() < 2 {
            return None;
        }
        let f = ((x - self.x) / self.step).clamp(0.0, (self.heights.len() - 1) as f32);
        let i = (f.floor() as usize).min(self.heights.len() - 2);
        let t = f - i as f32;
        let a = self.heights[i];
        let b = self.heights[i + 1];
        Some(a + (b - a) * t)
    }

    /// Height at a local offset from the piece start (used while generating features).
    pub fn height_local(&self, local_x: f32) -> f32 {
        let f = (local_x / self.step).clamp(0.0, (self.heights.len() - 1) as f32);
        let i = (f.floor() as usize).min(self.heights.len() - 2);
        let t = f - i as f32;
        self.heights[i] + (self.heights[i + 1] - self.heights[i]) * t
    }
}

#[derive(Clone)]
pub struct Hazard {
    pub x: f32,
    /// World y of the rock base (on the ground surface).
    pub y: f32,
    pub height: f32,
    pub seed: u32,
    pub broken: bool,
}

impl Hazard {
    /// Generous, readable collision box around the sharp rock cluster.
    pub fn hit_box(&self) -> (f32, f32, f32, f32) {
        (
            self.x - 14.0,
            self.y - self.height + 3.0,
            self.x + 14.0,
            self.y + 2.0,
        )
    }
}

#[derive(Clone)]
pub struct Lantern {
    pub x: f32,
    pub y: f32,
    pub phase: f32,
    pub collected: bool,
}

pub struct Terrain {
    pub pieces: Vec<GroundPiece>,
    pub hazards: Vec<Hazard>,
    pub lanterns: Vec<Lantern>,
    pub next_x: f32,
    next_y: f32,
    initial_end: f32,
    initial_y: f32,
    rng: Rng,
}

impl Terrain {
    pub fn new(ground_y: f32, seed: u64) -> Self {
        let mut terrain = Self {
            pieces: Vec::new(),
            hazards: Vec::new(),
            lanterns: Vec::new(),
            next_x: 0.0,
            next_y: ground_y,
            initial_end: 0.0,
            initial_y: ground_y,
            rng: Rng::new(seed),
        };
        terrain.reset(ground_y, seed);
        terrain
    }

    /// Rebuilds the world with a long, safe opening plateau and a welcoming lantern arc.
    pub fn reset(&mut self, ground_y: f32, seed: u64) {
        self.pieces.clear();
        self.hazards.clear();
        self.lanterns.clear();
        self.rng = Rng::new(seed ^ 0x9E37_79B9_7F4A_7C15);
        self.initial_y = ground_y;

        let heights = vec![ground_y; INITIAL_STEPS + 1];
        let first = GroundPiece {
            x: INITIAL_START,
            step: STEP,
            heights,
            seed: 0x51A7_C0DE,
        };
        let end_x = first.end_x();
        self.initial_end = end_x;
        self.pieces.push(first);
        self.next_x = end_x;
        self.next_y = ground_y;

        // First jump tutorial, also visible behind the main menu.
        let arc = [
            (598.0, 62.0),
            (652.0, 86.0),
            (706.0, 97.0),
            (760.0, 86.0),
            (814.0, 62.0),
        ];
        for (i, (x, h)) in arc.iter().enumerate() {
            self.lanterns.push(Lantern {
                x: *x,
                y: ground_y - *h,
                phase: i as f32 * 0.85,
                collected: false,
            });
        }
    }

    #[inline]
    pub fn initial_y(&self) -> f32 {
        self.initial_y
    }

    /// Surface height at world x, or `None` over a chasm.
    pub fn height_at(&self, x: f32) -> Option<f32> {
        for piece in self.pieces.iter().rev() {
            if piece.contains(x) {
                return piece.height_at(x);
            }
        }
        None
    }

    /// Generates new ground until the terrain reaches past `until_x`.
    pub fn ensure_ahead(&mut self, until_x: f32) {
        while self.next_x < until_x {
            self.generate_piece();
        }
    }

    /// Removes old pieces, hazards and lanterns behind the camera.
    pub fn cull_before(&mut self, cutoff_x: f32) {
        self.pieces.retain(|p| p.end_x() > cutoff_x);
        self.hazards.retain(|h| h.x > cutoff_x && !h.broken);
        self.lanterns.retain(|l| l.x > cutoff_x && !l.collected);
    }

    fn difficulty(&self, x: f32) -> f32 {
        ((x - self.initial_end) / 12_000.0).clamp(0.0, 1.0)
    }

    fn generate_piece(&mut self) {
        let gap_start = self.next_x;
        let prev_y = self.next_y;
        let diff = self.difficulty(gap_start);

        // 1. Chasm + reward arc above it.
        let gap = self.rng.range(88.0, 136.0 + diff * 55.0);
        let gap_end = gap_start + gap;
        let mut count = 3usize;
        if diff > 0.30 && self.rng.chance(0.45) {
            count += 1;
        }
        if diff > 0.68 && self.rng.chance(0.35) {
            count += 1;
        }
        let peak = 72.0 + diff * 20.0 + self.rng.range(-5.0, 5.0);
        for i in 0..count {
            let mut t = i as f32 / (count - 1) as f32;
            t = t.clamp(0.0, 1.0);
            let x = gap_start - 8.0 + (gap + 16.0) * t;
            let y = prev_y - 56.0 - peak * (PI * t).sin();
            self.lanterns.push(Lantern {
                x,
                y,
                phase: self.rng.range(0.0, 6.28),
                collected: false,
            });
        }

        // 2. Ground piece with a gentle, readable silhouette.
        let steps = 16 + (self.rng.unit() * 11.0) as usize;
        let width = steps as f32 * STEP;
        let piece_seed = self.rng.next_u32();
        let shape = (self.rng.unit() * 4.0) as u32;
        let mut end_y: f32;
        let bump: f32;
        match shape {
            0 => {
                // Soft hill.
                bump = -self.rng.range(24.0, 58.0);
                end_y = prev_y + self.rng.range(-10.0, 10.0);
            }
            1 => {
                // Descending slope.
                end_y = (prev_y + self.rng.range(28.0, 68.0)).min(MAX_GROUND_Y);
                bump = self.rng.range(-8.0, 8.0);
            }
            2 => {
                // Ascending slope.
                end_y = (prev_y - self.rng.range(28.0, 68.0)).max(MIN_GROUND_Y);
                bump = self.rng.range(-8.0, 8.0);
            }
            _ => {
                // Light valley.
                bump = self.rng.range(16.0, 36.0);
                end_y = prev_y + self.rng.range(-8.0, 8.0);
            }
        }
        end_y = end_y.clamp(MIN_GROUND_Y, MAX_GROUND_Y);

        let mut heights = Vec::with_capacity(steps + 1);
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let s = t * t * (3.0 - 2.0 * t);
            let h = prev_y + (end_y - prev_y) * s + bump * (PI * t).sin();
            heights.push(h.clamp(MIN_GROUND_Y, MAX_GROUND_Y));
        }
        let piece = GroundPiece {
            x: gap_end,
            step: STEP,
            heights,
            seed: piece_seed,
        };
        end_y = *piece.heights.last().unwrap_or(&end_y);

        // 3. Hazards and guiding lanterns.
        let mut hazards_added: Vec<(f32, f32, f32)> = Vec::new();
        let hazard_chance = 0.46 + 0.30 * diff;
        if self.rng.chance(hazard_chance) {
            let mut hazard_count = 1usize;
            if steps >= 23 && (gap_start - self.initial_end) > 1600.0 && self.rng.chance(0.28 + 0.15 * diff) {
                hazard_count = 2;
            }
            for k in 0..hazard_count {
                let frac = if hazard_count == 1 {
                    self.rng.range(0.38, 0.62)
                } else if k == 0 {
                    self.rng.range(0.28, 0.37)
                } else {
                    self.rng.range(0.63, 0.72)
                };
                let local_x = width * frac;
                let hx = piece.x + local_x;
                let hy = piece.height_local(local_x);
                let h = self.rng.range(32.0, 43.0);
                let seed = self.rng.next_u32();
                self.hazards.push(Hazard {
                    x: hx,
                    y: hy,
                    height: h,
                    seed,
                    broken: false,
                });
                hazards_added.push((hx, hy, h));
            }
        }

        if hazards_added.is_empty() {
            if self.rng.chance(0.62) {
                let cx = piece.x + width * self.rng.range(0.36, 0.64);
                let lift = self.rng.range(48.0, 58.0);
                for i in -1..=1 {
                    let lx = cx + i as f32 * 54.0;
                    let local = (lx - piece.x).clamp(0.0, width);
                    let gy = piece.height_local(local);
                    let arc = 9.0 * (1.0 - (i as f32).abs());
                    self.lanterns.push(Lantern {
                        x: lx,
                        y: gy - lift - arc,
                        phase: self.rng.range(0.0, 6.28),
                        collected: false,
                    });
                }
            }
        } else {
            // Every sharp rock gets a readable lantern arc above it.
            for (hx, hy, _) in hazards_added {
                let xs = [hx - 54.0, hx, hx + 54.0];
                let ys = [hy - 50.0, hy - 128.0, hy - 50.0];
                for i in 0..3 {
                    self.lanterns.push(Lantern {
                        x: xs[i],
                        y: ys[i],
                        phase: self.rng.range(0.0, 6.28),
                        collected: false,
                    });
                }
            }
        }

        self.next_y = end_y;
        self.next_x = piece.end_x();
        self.pieces.push(piece);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_terrain_has_gaps_and_heights() {
        let mut terrain = Terrain::new(560.0, 42);
        assert_eq!(terrain.height_at(300.0), Some(560.0));
        terrain.ensure_ahead(20_000.0);
        assert!(terrain.pieces.len() > 15);
        let mut gaps = 0;
        for pair in terrain.pieces.windows(2) {
            let end = pair[0].end_x();
            let start = pair[1].x;
            assert!(start > end, "pieces should be separated by chasms");
            assert!(start - end >= 80.0 && start - end <= 200.0);
            gaps += 1;
        }
        assert!(gaps > 10);
        assert!(!terrain.lanterns.is_empty());
        for piece in &terrain.pieces {
            for h in &piece.heights {
                assert!(*h >= MIN_GROUND_Y - 0.01 && *h <= MAX_GROUND_Y + 0.01);
            }
        }
    }

    #[test]
    fn height_over_chasm_is_none() {
        let mut terrain = Terrain::new(560.0, 7);
        terrain.ensure_ahead(5000.0);
        let gap_mid = (terrain.pieces[0].end_x() + terrain.pieces[1].x) * 0.5;
        assert!(terrain.height_at(gap_mid).is_none());
    }
}
