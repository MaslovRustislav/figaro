//! The program's sign in the menu bar: a cursor made of dots. It stands still while
//! nothing goes on; it turns into a wave that follows the voice, a light runs over it
//! while the words are recognized or a plan is made, while the agent works it goes from
//! side to side and presses with a ring at each end, and it is green for a moment when
//! a task is done. One picture flows into the next (`toward`). This module only says
//! which dots are lit, so it can be tested without a screen; `menubar` and `mac` put
//! them there.

pub const COLS: usize = 17;
pub const ROWS: usize = 9;
/// Brightness of each dot, 0..1, from the top row down.
pub type Frame = [[f32; COLS]; ROWS];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dots {
    /// Ready for a command.
    Ready,
    /// Nobody would carry out a command.
    Off,
    Listening,
    Thinking,
    Working,
    Question,
    /// A task has just been done.
    Done,
    Problem,
}

impl Dots {
    pub const ALL: [(Dots, &'static str); 8] = [
        (Dots::Ready, "ready"),
        (Dots::Off, "off"),
        (Dots::Listening, "listening"),
        (Dots::Thinking, "thinking"),
        (Dots::Working, "working"),
        (Dots::Question, "question"),
        (Dots::Done, "done"),
        (Dots::Problem, "problem"),
    ];

    /// The colour on a `dark` menu bar or on a light one. None: as the menu bar paints
    /// its own icons, white or black.
    pub fn color(self, dark: bool) -> Option<u32> {
        let (on_dark, on_light) = match self {
            Dots::Ready | Dots::Off => return None,
            Dots::Listening | Dots::Working => (0xFFA366, 0xD9480F),
            Dots::Thinking => (0xD0C2FF, 0x6741D9),
            Dots::Question | Dots::Problem => (0xFFD166, 0xB35C00),
            Dots::Done => (0x8BE8B0, 0x1B8A4C),
        };
        Some(if dark { on_dark } else { on_light })
    }

    pub fn moves(self) -> bool {
        matches!(self, Dots::Listening | Dots::Thinking | Dots::Working | Dots::Question)
    }
}

const CURSOR: [&str; ROWS] = ["#......", "##.....", "###....", "####...", "#####..", "######.", "####...", "#..##..", "....##."];
const ASK: [&str; ROWS] = ["..###..", ".#...#.", ".....#.", "....#..", "...#...", "...#...", ".......", "...#...", "......."];
const ALERT: [&str; ROWS] = ["...#...", "...#...", "...#...", "...#...", "...#...", "...#...", ".......", "...#...", "......."];
const WIDE: usize = 7;
/// How far it can go to the right.
const WAY: f32 = (COLS - WIDE) as f32;
const MIDDLE: f32 = WAY / 2.0;

fn each(f: impl Fn(usize, usize) -> f32) -> Frame {
    std::array::from_fn(|r| std::array::from_fn(|c| f(r, c).clamp(0.0, 1.0)))
}

/// How much of the dot in row `r`, column `c` the sign covers with its left edge at
/// `x`; between two columns it lies on both, so it moves smoothly.
fn on(sign: &[&str; ROWS], x: f32, r: usize, c: usize) -> f32 {
    let at = |k: f32| (k >= 0.0 && k < WIDE as f32 && sign[r].as_bytes()[k as usize] == b'#') as u8 as f32;
    let k = c as f32 - x;
    let part = k - k.floor();
    at(k.floor()) * (1.0 - part) + at(k.floor() + 1.0) * part
}

/// Where the cursor is `t` seconds into the work, and how old the ring of its press is:
/// it goes over, presses, comes back and presses again.
fn travel(t: f32) -> (f32, Option<f32>) {
    const GO: f32 = 0.6;
    const STAY: f32 = 0.9;
    let part = t.max(0.0) % (2.0 * (GO + STAY));
    let (back, part) = (part >= GO + STAY, part % (GO + STAY));
    let k = (part / GO).min(1.0);
    let k = if k < 0.5 { 4.0 * k.powi(3) } else { 1.0 - (2.0 - 2.0 * k).powi(3) / 2.0 };
    let age = part - GO - 0.1;
    (if back { WAY - k * WAY } else { k * WAY }, (0.0..RING).contains(&age).then_some(age))
}

/// How long the ring of a press goes out from the cursor's tip.
const RING: f32 = 0.6;

/// How loud it is, 0..1, from the microphone's decibels.
pub fn loudness(db: f32) -> f32 {
    ((db + 55.0) / 40.0).clamp(0.0, 1.0)
}

/// The dots `t` seconds into the look; `level` is the loudness while listening.
pub fn frame(look: Dots, t: f32, level: f32) -> Frame {
    use std::f32::consts::TAU;
    let middle = |r, c| on(&CURSOR, MIDDLE, r, c);
    match look {
        Dots::Ready | Dots::Done => each(middle),
        Dots::Off => each(|r, c| 0.4 * middle(r, c)),
        Dots::Listening => each(|r, c| {
            let off = (c as f32 - (COLS / 2) as f32).abs();
            // tallest in the middle; each column goes up and down on its own
            let sway = 0.7 + 0.3 * (t * TAU * 1.6 + c as f32 * 1.9).sin();
            let half = 0.5 + (4.3 - off * 0.36) * (0.2 + 0.8 * level) * sway;
            half - (r as f32 - (ROWS / 2) as f32).abs() + 0.5
        }),
        Dots::Thinking => {
            // a light runs over it, over and over
            let x = (t * 9.0) % 19.0 - 1.0;
            each(|r, c| middle(r, c) * (0.38 + 0.62 * (-(c as f32 + r as f32 * 0.5 - x).powi(2) / 5.0).exp()))
        }
        Dots::Working => {
            let (x, ring) = travel(t);
            each(|r, c| {
                let ring = ring.map_or(0.0, |age| {
                    let off = (c as f32 - x).hypot(r as f32);
                    (1.0 - (off - age * 13.0).abs() / 1.1).max(0.0) * (1.0 - age / RING)
                });
                on(&CURSOR, x, r, c).max(ring)
            })
        }
        Dots::Question => {
            let lit = if t % 2.0 < 1.7 { 1.0 } else { 0.45 };
            each(|r, c| lit * on(&ASK, MIDDLE, r, c))
        }
        Dots::Problem => each(|r, c| on(&ALERT, MIDDLE, r, c)),
    }
}

/// The one picture of a look for a person who asked the system for less motion.
pub fn still(look: Dots) -> Frame {
    match look {
        Dots::Listening => frame(look, 0.0, 0.6),
        Dots::Thinking | Dots::Working => frame(Dots::Ready, 0.0, 0.0),
        _ => frame(look, 0.0, 0.0),
    }
}

/// The columns to show, so that a standing sign has no empty space at its sides: all of
/// them for what needs the width, and until the last dot there has gone out.
pub fn columns(look: Dots, lit: &Frame) -> std::ops::Range<usize> {
    let sign = MIDDLE as usize..MIDDLE as usize + WIDE;
    let wide = matches!(look, Dots::Listening | Dots::Working);
    if wide || lit.iter().any(|row| row.iter().enumerate().any(|(c, a)| *a > 0.0 && !sign.contains(&c))) {
        0..COLS
    } else {
        sign
    }
}

/// Brings the dots `dt` seconds nearer to `to`, so that one picture flows into another.
pub fn toward(lit: &mut Frame, to: &Frame, look: Dots, dt: f32) {
    // what moves by itself must not be smeared
    let slow = if look == Dots::Working { 0.043 } else { 0.09 };
    let k = 1.0 - (-dt / slow).exp();
    for (a, b) in lit.iter_mut().flatten().zip(to.iter().flatten()) {
        *a += (b - *a) * k;
        if (b - *a).abs() < 0.02 {
            *a = *b;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sum(f: &Frame) -> f32 {
        f.iter().flatten().sum()
    }

    #[test]
    fn the_wave_grows_with_the_voice_and_the_rest_stands_still_or_moves_as_it_says() {
        assert!(sum(&frame(Dots::Listening, 0.0, 1.0)) > 1.8 * sum(&frame(Dots::Listening, 0.0, 0.0)));
        assert!(sum(&frame(Dots::Listening, 0.0, 0.0)) > 3.0, "silence still shows that it listens");
        for (look, name) in Dots::ALL {
            let moved = (1..40).any(|k| frame(look, k as f32 * 0.05, 0.5) != frame(look, 0.0, 0.5));
            assert_eq!(moved, look.moves(), "{name}");
        }
    }

    #[test]
    fn at_work_the_cursor_goes_to_both_sides_and_presses_there() {
        let at: Vec<_> = (0..300).map(|k| travel(k as f32 * 0.01)).collect();
        for side in [0.0, WAY] {
            assert!(at.iter().any(|(x, ring)| ring.is_some() && *x == side), "{side}");
        }
        assert!(at.iter().all(|(x, ring)| (0.0..=WAY).contains(x) && (ring.is_none() || *x == 0.0 || *x == WAY)));
    }

    #[test]
    fn only_the_wave_and_the_work_take_the_whole_width() {
        for (look, name) in Dots::ALL {
            let wide = matches!(look, Dots::Listening | Dots::Working);
            for k in 0..60 {
                let n = columns(look, &frame(look, k as f32 * 0.05, 0.5)).len();
                assert_eq!(n, if wide { COLS } else { WIDE }, "{name}");
            }
        }
        assert_eq!(columns(Dots::Ready, &still(Dots::Listening)).len(), COLS, "the wave is not cut off while it fades");
    }

    #[test]
    fn one_picture_flows_into_another_and_then_rests() {
        for (from, _) in Dots::ALL {
            for (look, name) in Dots::ALL {
                let (mut lit, to) = (still(from), still(look));
                let first = lit;
                toward(&mut lit, &to, look, 0.033);
                assert!(first == to || lit != to, "{from:?} jumps to {name}");
                for _ in 0..30 {
                    toward(&mut lit, &to, look, 0.033);
                }
                assert_eq!(lit, to, "{from:?} to {name}");
            }
        }
    }
}
