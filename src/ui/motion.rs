//! Deterministic ASCII motion engine: broom physics, dust particles, sparkles, and UI tweens.
//!
//! All stepping is pure and driven by `dt: f32` (seconds) with a tiny LCG PRNG,
//! so animations render smoothly at 30-60 fps in a real terminal AND stay
//! 100% deterministic in headless `TestBackend` tests. Respects
//! `SWEEP_REDUCE_MOTION=1` for instant, static accessibility mode.

use crate::ui::art;
use crate::ui::theme::{self, Palette};
use ratatui::style::Style;
use ratatui::text::{Line, Span};

/// Whether reduced motion is requested via `SWEEP_REDUCE_MOTION`.
pub fn reduce_motion_enabled() -> bool {
    std::env::var("SWEEP_REDUCE_MOTION")
        .ok()
        .is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes"))
}

/// Tiny deterministic LCG PRNG (no extra crate dependency).
#[derive(Debug, Clone, Copy)]
struct Lcg(u64);

impl Lcg {
    const fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next_u32(&mut self) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 32) as u32
    }

    /// Uniform float in `[0.0, 1.0)`.
    fn next_f32(&mut self) -> f32 {
        (self.next_u32() as f32) / (u32::MAX as f32)
    }
}

/// Operating mode for the animated ASCII broom stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BroomMode {
    /// Glides back and forth while scanning rules.
    Patrol,
    /// Advances across the floor pushing back a shrinking clutter pile.
    Sweep,
    /// Spotless floor with resting broom and twinkling sparkles.
    Victory,
}

/// One floating dust mote or sparkle particle in normalized stage coordinates.
/// `x` is in `0.0..=1.0` (left to right), `y` is row offset above floor (`>= 0.0`).
#[derive(Debug, Clone, Copy)]
pub struct DustParticle {
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub age: f32,
    pub ttl: f32,
    pub sparkle: bool,
    pub tint: u8, // 0 = mono, 1 = safe, 2 = caution, 3 = destructive
}

/// Pure, deterministic ASCII broom + particle physics scene.
#[derive(Debug, Clone)]
pub struct BroomScene {
    pub mode: BroomMode,
    pub time: f32,
    pub broom_x: f32,
    pub broom_dir: f32,
    pub progress: f32,
    pub reduce_motion: bool,
    pub particles: Vec<DustParticle>,
    spawn_accum: f32,
    rng: Lcg,
}

impl Default for BroomScene {
    fn default() -> Self {
        Self::new(BroomMode::Patrol, reduce_motion_enabled())
    }
}

impl BroomScene {
    pub fn new(mode: BroomMode, reduce_motion: bool) -> Self {
        Self {
            mode,
            time: 0.0,
            broom_x: match mode {
                BroomMode::Patrol => 0.25,
                BroomMode::Sweep => 0.08,
                BroomMode::Victory => 0.78,
            },
            broom_dir: 1.0,
            progress: 0.0,
            reduce_motion,
            particles: Vec::with_capacity(48),
            spawn_accum: 0.0,
            rng: Lcg::new(0x5AEE_9C1E_A411_2026),
        }
    }

    pub fn set_mode(&mut self, mode: BroomMode) {
        if self.mode == mode {
            return;
        }
        self.mode = mode;
        if mode == BroomMode::Victory {
            self.particles.clear();
            self.broom_x = 0.78;
            if !self.reduce_motion {
                // Seed a cheerful burst of victory sparkles right away.
                for _ in 0..10 {
                    self.spawn_sparkle();
                }
            }
        } else if mode == BroomMode::Sweep {
            self.broom_x = self.progress.clamp(0.0, 1.0) * 0.68 + 0.08;
        }
    }

    /// Advance physics by `dt` seconds given task progress in `0.0..=1.0`.
    pub fn step(&mut self, dt: f32, progress: f32) {
        let dt = dt.clamp(0.0, 0.25);
        self.progress = progress.clamp(0.0, 1.0);
        if self.reduce_motion {
            self.particles.clear();
            self.broom_x = match self.mode {
                BroomMode::Patrol => 0.40,
                BroomMode::Sweep => (self.progress * 0.68 + 0.08).clamp(0.08, 0.76),
                BroomMode::Victory => 0.78,
            };
            return;
        }
        self.time += dt;

        match self.mode {
            BroomMode::Patrol => {
                // Smooth ping-pong patrol across the middle floor track.
                self.broom_x += self.broom_dir * dt * 0.26;
                if self.broom_x >= 0.66 {
                    self.broom_x = 0.66;
                    self.broom_dir = -1.0;
                } else if self.broom_x <= 0.14 {
                    self.broom_x = 0.14;
                    self.broom_dir = 1.0;
                }
                self.spawn_accum += dt;
                while self.spawn_accum >= 0.08 {
                    self.spawn_accum -= 0.08;
                    self.spawn_dust(self.broom_x + self.broom_dir * 0.06, true);
                }
            }
            BroomMode::Sweep => {
                // Ease broom steadily toward the clutter front.
                let target_x = (self.progress * 0.68 + 0.08).clamp(0.08, 0.76);
                let ease = (dt * 7.5).min(1.0);
                self.broom_x += (target_x - self.broom_x) * ease;
                self.broom_dir = 1.0;
                self.spawn_accum += dt;
                while self.spawn_accum >= 0.045 {
                    self.spawn_accum -= 0.045;
                    self.spawn_dust(self.broom_x + 0.08, false);
                }
            }
            BroomMode::Victory => {
                self.broom_x = 0.78;
                self.spawn_accum += dt;
                while self.spawn_accum >= 0.16 {
                    self.spawn_accum -= 0.16;
                    self.spawn_sparkle();
                }
            }
        }

        // Update particles with gentle buoyancy + drag.
        for p in &mut self.particles {
            p.age += dt;
            p.x += p.vx * dt;
            p.y += p.vy * dt;
            p.vx *= 1.0 - (dt * 1.4).min(0.4);
            if p.sparkle {
                p.vy *= 1.0 - (dt * 0.8).min(0.3);
            } else {
                p.vy = (p.vy - dt * 0.35).max(-0.2);
            }
        }
        self.particles.retain(|p| p.age < p.ttl && p.y >= 0.0);
        if self.particles.len() > 60 {
            let overflow = self.particles.len() - 60;
            self.particles.drain(0..overflow);
        }
    }

    fn spawn_dust(&mut self, origin_x: f32, subtle_flecks: bool) {
        let dir = self.broom_dir;
        let vx = dir * (0.08 + self.rng.next_f32() * 0.14);
        let vy = 1.1 + self.rng.next_f32() * 2.2;
        let ttl = 0.55 + self.rng.next_f32() * 0.55;
        let roll = self.rng.next_f32();
        let tint = if subtle_flecks {
            if roll > 0.90 {
                1
            } else if roll > 0.85 {
                2
            } else {
                0
            }
        } else if roll > 0.84 {
            1
        } else if roll > 0.76 {
            2
        } else if roll > 0.72 {
            3
        } else {
            0
        };
        self.particles.push(DustParticle {
            x: (origin_x + (self.rng.next_f32() - 0.5) * 0.04).clamp(0.02, 0.98),
            y: 0.3 + self.rng.next_f32() * 0.6,
            vx,
            vy,
            age: 0.0,
            ttl,
            sparkle: false,
            tint,
        });
    }

    fn spawn_sparkle(&mut self) {
        let x = 0.10 + self.rng.next_f32() * 0.62;
        let y = 0.6 + self.rng.next_f32() * 3.0;
        self.particles.push(DustParticle {
            x,
            y,
            vx: (self.rng.next_f32() - 0.5) * 0.02,
            vy: 0.35 + self.rng.next_f32() * 0.45,
            age: 0.0,
            ttl: 0.9 + self.rng.next_f32() * 0.8,
            sparkle: true,
            tint: if self.rng.next_f32() > 0.55 { 1 } else { 0 },
        });
    }

    /// Current broom swing pose index (`0..4`).
    pub fn pose(&self) -> usize {
        if self.reduce_motion {
            return 1;
        }
        let speed = match self.mode {
            BroomMode::Patrol => 5.5,
            BroomMode::Sweep => 9.0,
            BroomMode::Victory => 0.0,
        };
        ((self.time * speed) as usize) % 4
    }

    /// Render the stage cleanly as `height` lines of exact `width` columns.
    /// `height` should be at least 6 (5 broom rows + 1 floor row).
    pub fn render_lines(&self, width: u16, height: u16, palette: Palette) -> Vec<Line<'static>> {
        let w = width as usize;
        let h = height.max(6) as usize;
        if w < 16 {
            return vec![Line::raw(""); h];
        }
        let sym = palette.symbols();
        let floor_row = h - 1;
        let mut grid: Vec<Vec<(char, Style)>> = vec![vec![(' ', Style::default()); w]; h];

        // 1. Floor line (clean polished segment behind broom, slightly dimmer ahead).
        let broom_col = ((self.broom_x * (w.saturating_sub(13) as f32)).round() as usize)
            .min(w.saturating_sub(11));
        for (col, cell) in grid[floor_row].iter_mut().enumerate().take(w) {
            let style = if self.mode == BroomMode::Victory || col <= broom_col + 5 {
                palette.fg(theme::INK_BODY)
            } else {
                palette.dim()
            };
            *cell = (sym.floor, style);
        }

        // 2. Clutter pile ahead of the broom (Patrol & Sweep only).
        if self.mode != BroomMode::Victory {
            let clutter_start = (broom_col + 10).min(w);
            let remaining = (1.0 - self.progress).clamp(0.0, 1.0);
            let pile_span = ((w.saturating_sub(clutter_start) as f32) * remaining).ceil() as usize;
            let clutter_chars = if palette.unicode {
                ['░', '▒', '▓', '▒', '░']
            } else {
                ['.', ':', '#', '+', '.']
            };
            for offset in 0..pile_span {
                let col = clutter_start + offset;
                if col >= w.saturating_sub(2) {
                    break;
                }
                let depth_frac = offset as f32 / pile_span.max(1) as f32;
                let max_pile_h = if depth_frac < 0.25 {
                    1
                } else if depth_frac < 0.65 && remaining > 0.35 {
                    2
                } else {
                    1
                };
                for layer in 0..max_pile_h {
                    let row = floor_row.saturating_sub(1 + layer);
                    if row >= h {
                        continue;
                    }
                    let ch = clutter_chars[(col + layer) % clutter_chars.len()];
                    // Rare surgical signal flecks inside clutter pile.
                    let style = match (col * 7 + layer * 13) % 19 {
                        0 => palette.safe(),
                        7 => palette.caution(),
                        13 => palette.destructive(),
                        _ if layer == 0 => palette.fg(theme::INK_MUTED),
                        _ => palette.dim(),
                    };
                    grid[row][col] = (ch, style);
                }
            }
        }

        // 3. Broom sprite (always crisp monochrome bright/body ink).
        let sprite = if self.mode == BroomMode::Victory {
            &art::BROOM_VICTORY
        } else {
            art::broom_frame(palette.unicode, self.pose())
        };
        let top_row = floor_row.saturating_sub(sprite.len());
        for (i, line) in sprite.iter().enumerate() {
            let row = top_row + i;
            if row >= h {
                continue;
            }
            let style = if i < 3 {
                palette.fg(theme::INK_BODY) // handle
            } else {
                palette.bright() // ferrule + bristles pop crisply
            };
            for (j, ch) in line.chars().enumerate() {
                if ch == ' ' {
                    continue;
                }
                let col = broom_col + j;
                if col < w {
                    grid[row][col] = (ch, style);
                }
            }
        }

        // 4. Particles (dust motes & victory sparkles).
        for p in &self.particles {
            let col = (p.x * (w.saturating_sub(1) as f32)).round() as usize;
            let row_above = p.y.round() as usize;
            if col >= w || row_above == 0 || row_above > floor_row {
                continue;
            }
            let row = floor_row - row_above;
            let life = (p.age / p.ttl).clamp(0.0, 1.0);
            let ch = if p.sparkle {
                if life < 0.35 {
                    sym.dust[0]
                } else if life < 0.7 {
                    sym.dust[1]
                } else {
                    sym.dust[3]
                }
            } else {
                let idx = ((life * (sym.dust.len() - 1) as f32).round() as usize)
                    .clamp(1, sym.dust.len() - 1);
                sym.dust[idx]
            };
            let style = if p.tint == 1 {
                palette.safe()
            } else if p.tint == 2 {
                palette.caution()
            } else if p.tint == 3 {
                palette.destructive()
            } else if life < 0.3 {
                palette.bright()
            } else if life < 0.65 {
                palette.fg(theme::INK_BODY)
            } else {
                palette.muted()
            };
            if grid[row][col].0 == ' ' {
                grid[row][col] = (ch, style);
            }
        }

        // 5. Crisp victory label centered cleanly in open air above floor.
        if self.mode == BroomMode::Victory && floor_row >= 3 && w >= 24 {
            let label = "CLEAN";
            let label_col = (w.saturating_sub(label.len() + 4)) / 2;
            let label_row = floor_row.saturating_sub(3);
            let text = format!("{} {label} {}", sym.spark, sym.spark);
            for (i, ch) in text.chars().enumerate() {
                let col = label_col + i;
                if col < w {
                    let st = if ch == ' ' {
                        Style::default()
                    } else if i == 0 || i == text.chars().count().saturating_sub(1) {
                        palette.safe()
                    } else {
                        palette.bright_bold()
                    };
                    grid[label_row][col] = (ch, st);
                }
            }
        }

        // Pack consecutive cells with identical style into minimal `Span`s.
        grid.into_iter()
            .map(|row| {
                let mut spans: Vec<Span<'static>> = Vec::new();
                let mut cur_style = row[0].1;
                let mut buf = String::new();
                for (ch, st) in row {
                    if st == cur_style {
                        buf.push(ch);
                    } else {
                        spans.push(Span::styled(std::mem::take(&mut buf), cur_style));
                        cur_style = st;
                        buf.push(ch);
                    }
                }
                if !buf.is_empty() {
                    spans.push(Span::styled(buf, cur_style));
                }
                Line::from(spans)
            })
            .collect()
    }
}

/// Smooth ease-out odometer tween for displayed byte counters.
#[derive(Debug, Clone, Copy)]
pub struct AnimatedValue {
    pub target: u64,
    current: f64,
    reduce_motion: bool,
}

impl AnimatedValue {
    pub fn new(initial: u64, reduce_motion: bool) -> Self {
        Self {
            target: initial,
            current: initial as f64,
            reduce_motion,
        }
    }

    pub fn set_target(&mut self, target: u64) {
        self.target = target;
        if self.reduce_motion {
            self.current = target as f64;
        }
    }

    pub fn step(&mut self, dt: f32) {
        if self.reduce_motion {
            self.current = self.target as f64;
            return;
        }
        let target = self.target as f64;
        let diff = target - self.current;
        if diff.abs() < 1.0 {
            self.current = target;
            return;
        }
        let factor = (dt as f64 * 12.0).min(1.0);
        self.current += diff * factor;
        if (target - self.current).abs() < 0.5 || diff.abs() / target.max(1.0) < 0.002 {
            self.current = target;
        }
    }

    pub fn display(&self) -> u64 {
        self.current.round().max(0.0) as u64
    }

    pub fn is_settled(&self) -> bool {
        (self.target as f64 - self.current).abs() < 1.0
    }
}

/// Toggle ripple flash + mini spark marker for a checklist row.
#[derive(Debug, Clone)]
pub struct RowPulse {
    pub row_id: &'static str,
    pub progress: f32, // 0.0 -> 1.0 over ~0.35s
}

impl RowPulse {
    pub fn trigger(row_id: &'static str) -> Self {
        Self {
            row_id,
            progress: 0.0,
        }
    }

    pub fn step(&mut self, dt: f32) -> bool {
        self.progress += dt / 0.32;
        self.progress < 1.0
    }

    pub fn spark_suffix(&self, unicode: bool) -> &'static str {
        if self.progress < 0.33 {
            if unicode { " ·*" } else { " .*" }
        } else if self.progress < 0.66 {
            if unicode { " *·" } else { " *." }
        } else {
            if unicode { "  ·" } else { "  ." }
        }
    }
}

/// Header mini broom swish animation triggered on toggle/preset change.
#[derive(Debug, Clone, Copy, Default)]
pub struct MiniBroom {
    swish_remaining: f32,
}

impl MiniBroom {
    pub fn trigger(&mut self, reduce_motion: bool) {
        if !reduce_motion {
            self.swish_remaining = 0.24;
        }
    }

    pub fn step(&mut self, dt: f32) {
        if self.swish_remaining > 0.0 {
            self.swish_remaining = (self.swish_remaining - dt).max(0.0);
        }
    }

    pub fn is_swishing(&self) -> bool {
        self.swish_remaining > 0.0
    }
}

/// Modal open fade + horizontal mistype shake offset.
#[derive(Debug, Clone, Copy)]
pub struct ModalAnim {
    pub open_progress: f32,
    shake_time: f32,
    reduce_motion: bool,
}

impl ModalAnim {
    pub fn open(reduce_motion: bool) -> Self {
        Self {
            open_progress: if reduce_motion { 1.0 } else { 0.0 },
            shake_time: 0.0,
            reduce_motion,
        }
    }

    pub fn trigger_shake(&mut self) {
        if !self.reduce_motion {
            self.shake_time = 0.16;
        }
    }

    pub fn step(&mut self, dt: f32) {
        if self.reduce_motion {
            self.open_progress = 1.0;
            self.shake_time = 0.0;
            return;
        }
        self.open_progress = (self.open_progress + dt * 8.0).min(1.0);
        if self.shake_time > 0.0 {
            self.shake_time = (self.shake_time - dt).max(0.0);
        }
    }

    /// Horizontal cell offset during shake (`-2..=2`).
    pub fn shake_offset(&self) -> i16 {
        if self.shake_time <= 0.0 {
            return 0;
        }
        let phase = (self.shake_time * 55.0).sin();
        if phase > 0.25 {
            2
        } else if phase < -0.25 {
            -2
        } else {
            0
        }
    }

    /// True while a mistype flash should highlight the modal border.
    pub fn is_flashing(&self) -> bool {
        self.shake_time > 0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn broom_scene_advances_deterministically_and_animates() {
        let mut a = BroomScene::new(BroomMode::Patrol, false);
        let mut b = BroomScene::new(BroomMode::Patrol, false);
        let f0 = a.render_lines(60, 7, Palette::new(false, false));
        for _ in 0..8 {
            a.step(0.05, 0.3);
            b.step(0.05, 0.3);
        }
        let f1 = a.render_lines(60, 7, Palette::new(false, false));
        let f1_b = b.render_lines(60, 7, Palette::new(false, false));
        assert_eq!(f1, f1_b, "identical dt steps must yield identical frames");
        assert_ne!(f0, f1, "animation must move across ticks");
        assert!(!a.particles.is_empty(), "patrol should spawn dust motes");
    }

    #[test]
    fn broom_scene_ascii_mode_emits_only_ascii() {
        let mut scene = BroomScene::new(BroomMode::Sweep, false);
        for i in 0..12 {
            scene.step(0.05, i as f32 / 12.0);
        }
        for line in scene.render_lines(64, 8, Palette::new(false, false)) {
            let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
            assert!(text.is_ascii(), "non-ASCII leaked: {text:?}");
        }
    }

    #[test]
    fn broom_scene_victory_mode_renders_clean_label() {
        let mut scene = BroomScene::new(BroomMode::Victory, false);
        scene.step(0.05, 1.0);
        let rendered: String = scene
            .render_lines(64, 8, Palette::new(false, true))
            .iter()
            .map(|l| l.to_string())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(rendered.contains("CLEAN"), "{rendered}");
    }

    #[test]
    fn reduce_motion_keeps_scene_and_tweens_static() {
        let mut scene = BroomScene::new(BroomMode::Patrol, true);
        let start_x = scene.broom_x;
        scene.step(0.2, 0.5);
        assert_eq!(scene.broom_x, 0.40);
        assert!(scene.particles.is_empty());
        assert!(start_x == 0.40 || scene.broom_x == 0.40);

        let mut val = AnimatedValue::new(0, true);
        val.set_target(1024);
        assert_eq!(val.display(), 1024);
    }

    #[test]
    fn animated_value_converges_and_shake_decays() {
        let mut val = AnimatedValue::new(0, false);
        val.set_target(10_000);
        val.step(0.05);
        assert!(val.display() > 0 && val.display() < 10_000);
        for _ in 0..40 {
            val.step(0.05);
        }
        assert!(val.is_settled());
        assert_eq!(val.display(), 10_000);

        let mut modal = ModalAnim::open(false);
        modal.trigger_shake();
        assert!(modal.is_flashing());
        for _ in 0..10 {
            modal.step(0.03);
        }
        assert!(!modal.is_flashing());
        assert_eq!(modal.shake_offset(), 0);
    }
}
