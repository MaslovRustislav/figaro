//! A task that goes round in circles: the same steps from the same screen, over and over.
//!
//! Each step goes through, so nothing fails and the task is not "stuck", but the screen comes
//! back to what it was. Told to the planner at the first repeat; the pilot stops the task when
//! it goes on.

use image::RgbImage;
use serde_json::Value;
use std::path::PathBuf;

/// The longest circle looked for, in rounds.
const LONGEST: usize = 3;
/// A pixel is another one from this difference of a channel.
const OTHER: u8 = 24;

struct Round {
    steps: String,
    window: String,
    /// The screen the steps were decided on.
    png: PathBuf,
}

#[derive(Default)]
pub struct Circles {
    past: Vec<Round>,
    /// Rounds in a row that closed a circle.
    pub rounds: usize,
}

impl Circles {
    /// A round has run `steps`, decided on `frame`. Does it repeat what was done before, from
    /// the same screens? A round that only waits is no part of a circle.
    pub fn closed(&mut self, steps: &[Value], frame: &Value) -> bool {
        let Some(steps) = signature(steps) else { return false };
        let ax = |k: &str| frame["ax"][k].as_str().unwrap_or("").to_string();
        self.past.push(Round { steps, window: format!("{} {}", ax("app"), ax("window_title")), png: frame["png"].as_str().unwrap_or("").into() });
        if self.past.len() > 2 * LONGEST {
            self.past.remove(0);
        }
        let n = self.past.len();
        let closed = (1..=LONGEST).filter(|k| n >= 2 * k).any(|k| {
            let pairs = || (n - k..n).map(|i| (&self.past[i - k], &self.past[i]));
            pairs().all(|(a, b)| a.steps == b.steps && a.window == b.window) && pairs().all(|(a, b)| same_picture(a, b))
        });
        self.rounds = if closed { self.rounds + 1 } else { 0 };
        closed
    }
}

/// The steps in one line; None when they only wait or look.
fn signature(steps: &[Value]) -> Option<String> {
    let line = |s: &Value| format!("{} {} {}", s["do"].as_str().unwrap_or("").trim(), s["target"], s["element"]);
    let waits = |s: &Value| s["do"].as_str().is_none_or(|d| d.trim().starts_with("sleep"));
    (!steps.iter().all(waits)).then(|| steps.iter().map(line).collect::<Vec<_>>().join("\n"))
}

fn same_picture(a: &Round, b: &Round) -> bool {
    let read = |r: &Round| image::open(&r.png).ok().map(|i| i.to_rgb8());
    matches!((read(a), read(b)), (Some(a), Some(b)) if same(&a, &b))
}

/// Nothing differs but the clock (the strips at the top and the bottom are not compared) and a
/// blinking caret. A digit that changed is another screen: that is how a counter moves.
fn same(a: &RgbImage, b: &RgbImage) -> bool {
    if a.dimensions() != b.dimensions() {
        return false;
    }
    let (w, h) = a.dimensions();
    let strip = h / 20;
    let mut across: Option<(u32, u32)> = None;
    for y in strip..h - strip {
        for x in 0..w {
            let (p, q) = (a.get_pixel(x, y).0, b.get_pixel(x, y).0);
            if p.iter().zip(q).any(|(p, q)| p.abs_diff(q) >= OTHER) {
                let (l, r) = across.map_or((x, x), |(l, r)| (l.min(x), r.max(x)));
                if r - l > 2 {
                    return false;
                }
                across = Some((l, r));
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    struct Dir(PathBuf);
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// A screen with a mark `at`, `wide` pixels wide.
    fn screen(dir: &Dir, name: &str, at: (u32, u32), wide: u32) -> Value {
        let mut i = RgbImage::from_pixel(200, 100, image::Rgb([240, 240, 240]));
        for y in at.1..at.1 + 10 {
            for x in at.0..at.0 + wide {
                i.put_pixel(x, y, image::Rgb([0, 0, 0]));
            }
        }
        let p = dir.0.join(format!("{}.png", name));
        i.save(&p).unwrap();
        json!({"png": p.to_str().unwrap(), "ax": {"app": "Notes", "window_title": "List"}})
    }

    #[test]
    fn a_circle_is_the_same_steps_from_the_same_screens() {
        let dir = Dir(std::env::temp_dir().join(format!("figaro-circles-{}", std::process::id())));
        std::fs::create_dir_all(&dir.0).unwrap();
        let (a, b) = (screen(&dir, "a", (50, 40), 8), screen(&dir, "b", (90, 40), 8));
        let (caret, clock) = (screen(&dir, "caret", (50, 40), 8), screen(&dir, "clock", (50, 40), 8));
        let step = |d: &str| vec![json!({"do": d})];
        let run = |rounds: &[(&str, &Value)]| {
            let mut c = Circles::default();
            rounds.iter().map(|(d, f)| c.closed(&step(d), f)).collect::<Vec<_>>()
        };
        // back and forth between two screens
        assert_eq!(run(&[("click «Next»", &a), ("click «Back»", &b), ("click «Next»", &a), ("click «Back»", &b)]), [false, false, false, true]);
        // the end of a page: scrolling moves nothing
        assert_eq!(run(&[("scroll 600", &a), ("scroll 600", &a)]), [false, true]);
        assert_eq!(run(&[("scroll 600", &a), ("scroll 600", &b)]), [false, false], "the page moves");
        assert_eq!(run(&[("click «Next»", &a), ("click «More»", &a)]), [false, false]);
        assert_eq!(run(&[("sleep 30000", &a), ("sleep 30000", &a)]), [false, false], "waiting is not a circle");
        assert_eq!(run(&[("click «Next»", &caret), ("click «Next»", &clock)]), [false, true]);
        let mut c = Circles::default();
        for want in [0, 1, 2] {
            c.closed(&step("scroll 600"), &a);
            assert_eq!(c.rounds, want);
        }
        c.closed(&step("scroll 600"), &b);
        assert_eq!(c.rounds, 0);
    }

    #[test]
    fn a_caret_and_a_clock_are_not_another_screen_but_a_digit_is() {
        let blank = RgbImage::from_pixel(200, 100, image::Rgb([240, 240, 240]));
        let with = |x0: u32, y0: u32, w: u32, h: u32| {
            let mut i = blank.clone();
            (y0..y0 + h).for_each(|y| (x0..x0 + w).for_each(|x| i.put_pixel(x, y, image::Rgb([0, 0, 0]))));
            i
        };
        assert!(same(&blank, &with(60, 40, 2, 12)), "a caret");
        assert!(same(&blank, &with(150, 0, 30, 4)) && same(&blank, &with(150, 96, 30, 4)), "a clock");
        assert!(!same(&blank, &with(60, 40, 6, 9)), "a digit");
        assert!(!same(&blank, &RgbImage::new(100, 100)));
    }
}
