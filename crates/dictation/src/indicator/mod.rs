//! The dictation indicator: a "pill" with a grid of dots that respond to the voice. It is drawn into an ordinary
//! buffer, so the same picture goes both to the floating window and to the preview in the settings.
mod tuning;

pub use tuning::{load_tuning, save_tuning, tuning_path, Knob, Tuning, KNOBS};

use crate::settings::ProcessingLook;
use std::collections::VecDeque;
use std::f32::consts::{PI, TAU};

pub const COLUMNS: usize = 43;
pub const ROWS: usize = 9;
pub const PITCH: f32 = 2.6;
pub const WIDTH: f32 = 112.0;
pub const PROCESSING_WIDTH: f32 = 76.0;
pub const HEIGHT: f32 = 26.0;
/// The size of the canvas around the pill (with room for the shadow and the glow), in screen points.
pub const CANVAS: (f32, f32) = (152.0, 56.0);

const AUTO_PEAK_DB: f32 = -30.0;
const AUTO_ROOM_DB: f32 = -55.0;
const AUTO_RELEASE_S: f32 = 3.0;

/// The calculation step; the loudness history is written at this rate.
const STEP_S: f32 = 1.0 / 120.0;
/// How many steps of history to remember so that the leftmost column has enough even at the slowest scrolling.
const HISTORY: usize = ((COLUMNS - 1) as f32 * PITCH / tuning::SLOWEST_HISTORY_SPEED / STEP_S) as usize + 2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stage {
    Hidden,
    Listening,
    Processing(ProcessingLook),
    Done,
    Failed,
}

#[derive(Clone, Copy)]
struct Spring {
    value: f32,
    speed: f32,
}

impl Spring {
    fn at(value: f32) -> Spring {
        Spring { value, speed: 0.0 }
    }

    fn step(&mut self, target: f32, dt: f32, tuning: &Tuning) {
        let omega = TAU / tuning.transition;
        let damping = 2.0 * (1.0 - tuning.bounce) * omega;
        self.speed += (omega * omega * (target - self.value) - damping * self.speed) * dt;
        self.value += self.speed * dt;
    }
}

/// Adjusts the sensitivity to the voice and the room.
struct AutoLevel {
    peak: f32,
    room: f32,
}

impl AutoLevel {
    fn level(&mut self, db: f32, dt: f32, tuning: &Tuning) -> f32 {
        if !tuning.auto_level {
            return ((db - tuning.noise_floor) / (-10.0 - tuning.noise_floor)).clamp(0.0, 1.0);
        }
        let drift = (dt / AUTO_RELEASE_S).min(1.0);
        if db > self.peak {
            self.peak = db;
        } else {
            self.peak += (AUTO_PEAK_DB - self.peak) * drift;
        }
        if db > tuning.noise_floor {
            if db < self.room {
                self.room += (db - self.room) * (dt * 4.0).min(1.0);
            } else {
                self.room += (AUTO_ROOM_DB - self.room) * drift;
            }
        }
        if db <= tuning.noise_floor {
            return 0.0;
        }
        ((db - self.room) / (self.peak - self.room).max(8.0)).clamp(0.0, 1.0)
    }
}

pub struct DotScope {
    pub tuning: Tuning,
    /// The brightness and "freshness" of every dot.
    dots: Vec<(f32, f32)>,
    history: VecDeque<f32>,
    auto: AutoLevel,
    level: f32,
    time: f32,
    stage_time: f32,
    pending: f32,
    stage: Stage,
    width: Spring,
    opacity: Spring,
    scale: Spring,
    softness: Spring,
    cool: Spring,
    fail: Spring,
}

impl Default for DotScope {
    fn default() -> Self {
        DotScope {
            tuning: Tuning::default(),
            dots: vec![(0.0, 0.0); COLUMNS * ROWS],
            history: VecDeque::from(vec![0.0; HISTORY]),
            auto: AutoLevel { peak: AUTO_PEAK_DB, room: AUTO_ROOM_DB },
            level: 0.0,
            time: 0.0,
            stage_time: 0.0,
            pending: 0.0,
            stage: Stage::Hidden,
            width: Spring::at(30.0),
            opacity: Spring::at(0.0),
            scale: Spring::at(0.9),
            softness: Spring::at(3.0),
            cool: Spring::at(0.0),
            fail: Spring::at(0.0),
        }
    }
}

impl DotScope {
    pub fn with_tuning(tuning: Tuning) -> DotScope {
        DotScope { tuning, ..Default::default() }
    }

    pub fn visible(&self) -> bool {
        self.stage != Stage::Hidden || self.opacity.value > 0.01
    }

    /// Moves the animation on by `dt` seconds. `db` is the loudness of the microphone.
    pub fn advance(&mut self, dt: f32, db: f32, stage: Stage) {
        if stage != self.stage {
            // A new appearance starts with a small blurred drop.
            if !self.visible() {
                *self = DotScope { tuning: self.tuning, ..DotScope::default() };
            }
            self.stage = stage;
            self.stage_time = 0.0;
        }
        self.pending = (self.pending + dt).min(0.25);
        while self.pending >= STEP_S {
            self.pending -= STEP_S;
            self.step(db);
        }
    }

    fn step(&mut self, db: f32) {
        let dt = STEP_S;
        self.time += dt;
        self.stage_time += dt;
        let tuning = self.tuning.sanitized();
        let heard = if self.stage == Stage::Listening { self.auto.level(db, dt, &tuning) } else { 0.0 };
        let rate = if heard > self.level { tuning.response * 4.0 } else { 1.0 / tuning.release };
        self.level += (heard - self.level) * (dt * rate).min(1.0);
        self.history.push_front(self.level);
        self.history.pop_back();

        let shown = !matches!(self.stage, Stage::Hidden);
        let processing = matches!(self.stage, Stage::Processing(_));
        let narrow = processing || self.stage == Stage::Done;
        let wide = if !shown { 30.0 } else if narrow { tuning.processing_width } else { tuning.width };
        self.width.step(wide, dt, &tuning);
        self.opacity.step(if shown { 1.0 } else { 0.0 }, dt, &tuning);
        self.scale.step(if shown { 1.0 } else { 0.9 }, dt, &tuning);
        self.softness.step(if shown { 0.0 } else { 3.0 }, dt, &tuning);
        self.cool.step(if processing { 1.0 } else { 0.0 }, dt, &tuning);
        self.fail.step(if self.stage == Stage::Failed { 1.0 } else { 0.0 }, dt, &tuning);

        let keep = (-dt / (tuning.phosphor * 0.16)).exp();
        let column_age = PITCH / tuning.history_speed / STEP_S;
        for i in 0..COLUMNS {
            let u = i as f32 / (COLUMNS - 1) as f32;
            let age = ((COLUMNS - 1 - i) as f32 * column_age) as usize;
            let past = self.history.get(age).copied().unwrap_or(0.0);
            for j in 0..ROWS {
                let y = j as f32 - (ROWS - 1) as f32 / 2.0;
                let target = self.target(u, y, past, &tuning);
                let dot = &mut self.dots[j * COLUMNS + i];
                let faded = dot.0 * keep;
                *dot = if target >= faded { (target, 1.0) } else { (faded, (dot.1 - dt * 5.0).max(0.0)) };
            }
        }
    }

    /// The brightness a dot aims at in column `u` (0…1) at a height of `y` rows from the middle.
    fn target(&self, u: f32, y: f32, amp: f32, tuning: &Tuning) -> f32 {
        let envelope = (PI * u).sin().max(0.0).powf(0.55);
        let reach = (ROWS - 1) as f32 / 2.0;
        let line = |centre: f32, thickness: f32| (-((y - centre) / thickness).powi(2)).exp();
        match self.stage {
            Stage::Hidden | Stage::Done => 0.0,
            Stage::Listening => {
                let size = (0.1 + 0.9 * amp) * envelope * reach;
                let mut power: f32 = 0.22 * envelope * line(0.0, 0.5);
                for (strand, weight) in [1.0f32, 0.64, 0.42].into_iter().enumerate() {
                    let phase = TAU * tuning.helix_cycles * u - self.time * TAU * 0.9 * tuning.braid_speed + strand as f32 * TAU / 3.0;
                    power = power.max(weight * (0.3 + 0.7 * amp) * envelope * line(size * phase.sin(), 0.62));
                }
                power.min(1.0)
            }
            Stage::Processing(ProcessingLook::Flow) => {
                let phase = TAU * tuning.helix_cycles * u - self.stage_time * TAU * 1.1;
                let size = 0.62 * reach * envelope;
                let a = line(size * phase.sin(), 0.65) * (0.55 + 0.4 * phase.cos().max(0.0));
                let b = line(-size * phase.sin(), 0.65) * (0.3 + 0.3 * (-phase.cos()).max(0.0));
                a.max(b) * envelope
            }
            Stage::Processing(ProcessingLook::Pulse) => {
                let wave = (self.stage_time / (tuning.shimmer_pass * 1.8)).fract() * 1.35;
                let away = (u - 0.5).abs() * 2.0;
                let ring = (-((away - wave) / 0.17).powi(2)).exp();
                (0.16 + 0.8 * ring) * line(0.0, 0.7 + 2.0 * ring) * envelope
            }
            Stage::Processing(ProcessingLook::Sweep) => {
                // The band goes almost from edge to edge: it used to spend a third of the time beyond the edge, and it
                // seemed that the look did not work. A fading trail stays behind it.
                let at = (self.stage_time / (tuning.shimmer_pass * 1.8)).fract() * 1.16 - 0.08;
                let behind = at - u;
                let band = (-(behind / if behind > 0.0 { 0.2 } else { 0.07 }).powi(2)).exp();
                (0.2 * line(0.0, 0.6) + 0.95 * band * line(0.0, 2.8)) * envelope.max(0.45)
            }
            Stage::Failed => {
                let beat = 0.65 + 0.35 * (self.stage_time * TAU * 1.5).cos();
                beat * envelope * line(0.0, 0.8)
            }
        }
    }

    /// Draws the indicator: RGBA with premultiplied alpha, `CANVAS` × `pixels_per_point`.
    pub fn render(&self, pixels_per_point: f32, dark: bool) -> (usize, usize, Vec<u8>) {
        let w = (CANVAS.0 * pixels_per_point).round() as usize;
        let h = (CANVAS.1 * pixels_per_point).round() as usize;
        let mut out = vec![0u8; w * h * 4];
        let opacity = self.opacity.value.clamp(0.0, 1.0);
        if opacity <= 0.003 {
            return (w, h, out);
        }
        let glow = self.tuning.sanitized().glow;
        let palette = Palette::new(dark, self.cool.value.clamp(0.0, 1.0), self.fail.value.clamp(0.0, 1.0));
        let scale = self.scale.value.max(0.01);
        let pixel = 1.0 / (pixels_per_point * scale);
        let aa = pixel * 0.75 + self.softness.value.max(0.0) * 0.72;
        let half = (self.width.value.max(HEIGHT) * 0.5, HEIGHT * 0.5);
        let radius = HEIGHT * 0.5;
        let presence = 0.5 + 0.5 * if self.stage == Stage::Listening { 1.0 } else { self.cool.value.clamp(0.0, 1.0) };
        let (unlit, full, curve) = if dark { (0.07, 0.96, 0.9) } else { (0.085, 1.0, 0.75) };
        let offset = ((COLUMNS - 1) as f32 * 0.5, (ROWS - 1) as f32 * 0.5);

        for py in 0..h {
            for px in 0..w {
                let x = (px as f32 + 0.5 - w as f32 * 0.5) / pixels_per_point / scale;
                let y = (py as f32 + 0.5 - h as f32 * 0.5) / pixels_per_point / scale;
                let mut color = [0.0f32; 4];
                let distance = rounded_box(x, y, half, radius);
                let below = rounded_box(x, y - 3.0, half, radius);
                over(&mut color, palette.shadow, palette.shadow[3] * (0.5 - 0.5 * (below / 6.5).tanh()));
                let shape = coverage(distance, aa);
                over(&mut color, palette.plate, palette.plate[3] * shape);
                over(&mut color, palette.rim, palette.rim[3] * coverage(distance.abs() - 0.3, aa));
                if shape > 0.0 {
                    let t = ((x * x + y * y).sqrt() / (34.0 + 20.0 * glow)).clamp(0.0, 1.0);
                    let strength = if dark { 0.3 } else { 0.19 } * 0.55 * glow.min(1.0);
                    let middle = mix(palette.base, palette.core, 0.5);
                    over(&mut color, mix(middle, palette.base, t), strength * (1.0 - t) * shape * self.level.max(self.cool.value * 0.5));

                    let ci = (x / PITCH + offset.0).round() as i32;
                    let cj = (y / PITCH + offset.1).round() as i32;
                    for dj in -1..=1 {
                        for di in -1..=1 {
                            let (i, j) = (ci + di, cj + dj);
                            if i < 0 || j < 0 || i >= COLUMNS as i32 || j >= ROWS as i32 {
                                continue;
                            }
                            let cx = (i as f32 - offset.0) * PITCH;
                            let cy = (j as f32 - offset.1) * PITCH;
                            // The dots at the edge of the pill dissolve.
                            let mask = smooth(1.4, 4.6, -rounded_box(cx, cy, half, radius));
                            if mask <= 0.0 {
                                continue;
                            }
                            let (power, fresh) = self.dots[j as usize * COLUMNS + i as usize];
                            let power = power.clamp(1e-5, 1.0);
                            let row = cy.abs() / half.1;
                            let floor = unlit * (1.0 - 0.7 * smooth(0.35, 0.95, row)) * presence;
                            let alpha = floor + (full - floor) * power.powf(curve * (1.4 - 0.4 * fresh));
                            let dot = (0.25 + 0.17 * power.powf(0.6))
                                * (1.0 + (0.82 + 0.18 * fresh - 1.0) * smooth(0.03, 0.2, power))
                                * PITCH;
                            let hot = (power * power * 1.1).clamp(0.0, 0.9) * (0.3 + 0.7 * fresh);
                            let tint = mix(palette.base, palette.core, hot);
                            let from = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt();
                            if power > 0.05 {
                                over(&mut color, tint, 0.132 * power * power * mask * shape * coverage(from - dot * 2.0, aa));
                            }
                            over(&mut color, tint, alpha * mask * shape * coverage(from - dot, aa));
                        }
                    }
                }
                let at = (py * w + px) * 4;
                for k in 0..4 {
                    out[at + k] = (color[k] * opacity * 255.0 + 0.5).clamp(0.0, 255.0) as u8;
                }
            }
        }
        (w, h, out)
    }
}

type Rgba = [f32; 4];

struct Palette {
    base: Rgba,
    core: Rgba,
    plate: Rgba,
    rim: Rgba,
    shadow: Rgba,
}

impl Palette {
    fn new(dark: bool, cool: f32, fail: f32) -> Palette {
        let c = |r, g, b| [r, g, b, 1.0];
        let (mut base, mut core, red_base, red_core, shift) = if dark {
            (c(0.86, 0.83, 0.77), c(0.98, 0.96, 0.92), c(1.0, 0.38, 0.31), c(1.0, 0.66, 0.60), (-0.22, -0.06))
        } else {
            (c(0.62, 0.53, 0.40), c(0.47, 0.38, 0.26), c(0.90, 0.27, 0.21), c(0.70, 0.18, 0.13), (-0.16, -0.05))
        };
        // While recognition is going on, the warm color cools.
        for color in [&mut base, &mut core] {
            color[0] = (color[0] + shift.0 * cool).clamp(0.0, 1.0);
            color[1] = (color[1] + shift.1 * cool).clamp(0.0, 1.0);
        }
        Palette {
            base: mix(base, red_base, fail),
            core: mix(core, red_core, fail),
            plate: if dark { [0.067, 0.067, 0.078, 0.94] } else { [0.988, 0.984, 0.977, 0.96] },
            rim: if dark { [1.0, 1.0, 1.0, 0.11] } else { [0.0, 0.0, 0.0, 0.09] },
            shadow: if dark { [0.0, 0.0, 0.0, 0.5] } else { [0.078, 0.094, 0.157, 0.2] },
        }
    }
}

fn mix(a: Rgba, b: Rgba, t: f32) -> Rgba {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

fn smooth(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn coverage(distance: f32, softness: f32) -> f32 {
    smooth(softness, -softness, distance)
}

fn rounded_box(x: f32, y: f32, half: (f32, f32), radius: f32) -> f32 {
    let qx = x.abs() - half.0 + radius;
    let qy = y.abs() - half.1 + radius;
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - radius
}

fn over(dst: &mut Rgba, color: Rgba, alpha: f32) {
    let a = alpha.clamp(0.0, 1.0);
    for k in 0..3 {
        dst[k] = color[k] * a + dst[k] * (1.0 - a);
    }
    dst[3] = a + dst[3] * (1.0 - a);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_whole_history_is_shown_at_the_slowest_speed() {
        let leftmost = ((COLUMNS - 1) as f32 * PITCH / tuning::SLOWEST_HISTORY_SPEED / STEP_S) as usize;
        assert!(leftmost < DotScope::default().history.len());
    }

    #[test]
    fn wild_tuning_does_not_break_the_animation() {
        let mut s = DotScope::with_tuning(Tuning { bounce: 2.0, transition: 0.0, ..Default::default() });
        for _ in 0..600 {
            s.advance(1.0 / 60.0, -20.0, Stage::Listening);
        }
        assert!(s.width.value.is_finite() && s.opacity.value <= 1.5);
    }

    #[test]
    fn hidden_is_transparent_and_listening_is_not() {
        let mut s = DotScope::default();
        assert!(s.render(1.0, true).2.iter().all(|b| *b == 0));
        for _ in 0..60 {
            s.advance(1.0 / 60.0, -20.0, Stage::Listening);
        }
        let (w, h, px) = s.render(1.0, true);
        assert!(px[(h / 2 * w + w / 2) * 4 + 3] > 200);
    }
}
