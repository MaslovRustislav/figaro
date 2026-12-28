//! Figaro's face from dots, on the orange plate at the top of the panel: it looks at the
//! pointer, blinks, sometimes winks, and its moustache twitches; while it hears the voice
//! the moustache moves with it. Only which dots there are, so it can be tested without a
//! screen; `mac` draws them and `menubar` decides when.

use super::dots::Dots;
use crate::logo;

type P = (f32, f32);

/// The plate, in points.
pub const SIZE: P = (292.0, 92.0);
/// From one dot to the next.
const STEP: f32 = 3.2;
/// The face lies on a square of this many points, with its corner here.
const SIDE: f32 = 100.0;
const CORNER: P = (186.0, -3.0);
/// The middle of the face.
pub const MIDDLE: P = (CORNER.0 + SIDE / 2.0, CORNER.1 + SIDE / 2.0);
/// How much of the plate's width is left to the words.
pub const WORDS: f32 = 164.0;

/// A dot of the picture: its middle, counted from the upper left corner, and its radius.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dot {
    pub at: P,
    pub r: f32,
    pub color: [f32; 3],
}

/// How the face looks at one moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    /// How far the eyes have turned, in the icon's units.
    pub look: P,
    /// How open each eye is, and how big both are.
    pub open: [f32; 2],
    pub big: f32,
    /// How far each half of the moustache has turned, in radians.
    pub hair: f32,
}

pub const STILL: Pose = Pose { look: (0.0, 0.0), open: [1.0, 1.0], big: 1.0, hair: 0.0 };

/// The face `t` seconds after the panel opened. `pointer` is on the plate's own scale and
/// may lie far outside it.
pub fn pose(t: f32, mood: Dots, level: f32, pointer: Option<P>) -> Pose {
    const TURN: f32 = 4.2;
    const FIRST: f32 = 1.2;
    let mut p = STILL;
    if let Some((x, y)) = pointer {
        let (dx, dy) = (x - CORNER.0 - SIDE / 2.0, y - CORNER.1 - SIDE / 2.0);
        let far = dx.hypot(dy).max(1.0);
        let k = (far / 60.0).min(1.0) / far;
        p.look = (dx * k * 7.0, dy * k * 5.0);
    }
    let beat = (t - FIRST).rem_euclid(TURN);
    if t > FIRST && beat < 0.24 {
        let shut = 1.0 - 0.92 * (std::f32::consts::PI * beat / 0.24).sin();
        // every third time with one eye only
        let wink = ((t - FIRST) / TURN) as u32 % 3 == 2;
        p.open = [if wink { 1.0 } else { shut }, shut];
    }
    if t > FIRST && (0.2..1.1).contains(&beat) {
        p.hair = ((beat - 0.2) / 0.9 * std::f32::consts::PI * 4.0).sin() * (1.1 - beat) * 0.22;
    }
    match mood {
        Dots::Listening => {
            p.big = 1.12;
            p.hair = level.clamp(0.0, 1.0) * 0.26 * (t * 17.0).sin();
        }
        // up, and from side to side: it thinks
        Dots::Thinking => p.look = ((t * 2.2).sin() * 6.0, -5.0),
        // it narrows its eyes with pleasure, and is half asleep with nobody to act
        Dots::Done => (p.open, p.big) = ([0.4; 2], 1.2),
        Dots::Off => p.open = p.open.map(|v| v.min(0.35)),
        Dots::Question => p.big = 1.15,
        _ => {}
    }
    p
}

fn turned((x, y): P, (cx, cy): P, a: f32) -> P {
    let (s, c) = a.sin_cos();
    (cx + (x - cx) * c - (y - cy) * s, cy + (x - cx) * s + (y - cy) * c)
}

/// What lies at `p` of the icon's square of 160 units.
fn colour(p: P, pose: &Pose) -> Option<[f32; 3]> {
    const EYE: f32 = 10.5;
    let hair = |p: P| {
        let q = turned(p, (80.0, 104.0), -pose.hair);
        q.1 > 84.0 && q.1 < 132.0 && logo::in_moustache(q)
    };
    if hair(p) || hair((logo::SIDE - p.0, p.1)) {
        return Some(logo::BROWN);
    }
    let eye = logo::EYES.iter().zip(pose.open).any(|(e, open)| {
        let (dx, dy) = (p.0 - e.0 - pose.look.0, p.1 - e.1 - pose.look.1);
        (dx / (EYE * pose.big)).hypot(dy / (EYE * pose.big * open)) <= 1.0
    });
    (eye || logo::in_nose((p.0 - pose.look.0 * 0.35, p.1 - pose.look.1 * 0.35))).then_some(logo::CREAM)
}

/// The dots of the face. In the first moments it grows from the middle; dots near the
/// pointer step aside.
pub fn face(t: f32, pose: &Pose, pointer: Option<P>) -> Vec<Dot> {
    const FINE: usize = 3;
    let unit = logo::SIDE / SIDE;
    let mut out = Vec::new();
    for_each(|x, y| {
        if x < CORNER.0 {
            return;
        }
        let (mut hits, mut sum) = (0, [0.0f32; 3]);
        for k in 0..FINE * FINE {
            let at = |v: f32, k: usize, from: f32| (v + ((k as f32 + 0.5) / FINE as f32 - 0.5) * STEP - from) * unit;
            if let Some(c) = colour((at(x, k % FINE, CORNER.0), at(y, k / FINE, CORNER.1)), pose) {
                hits += 1;
                (0..3).for_each(|i| sum[i] += c[i]);
            }
        }
        let lit = hits as f32 / (FINE * FINE) as f32;
        let off = (x - CORNER.0 - SIDE / 2.0).hypot(y - CORNER.1 - SIDE / 2.0);
        let grown = ((t * 260.0 - off) / 40.0).clamp(0.0, 1.0);
        if lit < 0.25 || grown == 0.0 {
            return;
        }
        let mut at = (x, y);
        if let Some(p) = pointer {
            let (dx, dy) = (x - p.0, y - p.1);
            let far = dx.hypot(dy) + 0.01;
            let push = (1.0 - far / (STEP * 6.0)).max(0.0);
            let by = push * push * STEP * 3.0 / far;
            at = (x + dx * by, y + dy * by);
        }
        out.push(Dot { at, r: STEP / 2.0 * (0.45 + 0.5 * lit) * grown, color: sum.map(|v| v / hits as f32) });
    });
    out
}

/// The faint dots of the empty plate: none under the words, more and more towards the face.
pub fn ground(round: f32) -> Vec<Dot> {
    let mut out = Vec::new();
    for_each(|x, y| {
        let r = STEP * 0.13 * ((x - SIZE.0 * 0.5) / (SIZE.0 * 0.2)).clamp(0.0, 1.0);
        // the corners of the plate are round
        let (cx, cy) = (x.clamp(round, SIZE.0 - round), y.clamp(round, SIZE.1 - round));
        if r > 0.05 && (x - cx).hypot(y - cy) < round - 1.0 {
            out.push(Dot { at: (x, y), r, color: [228.0, 112.0, 52.0] });
        }
    });
    out
}

fn for_each(mut f: impl FnMut(f32, f32)) {
    for j in 0..(SIZE.1 / STEP) as usize {
        for i in 0..(SIZE.0 / STEP) as usize {
            f((i as f32 + 0.5) * STEP, (j as f32 + 0.5) * STEP);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lit(p: &Pose, c: [f32; 3]) -> usize {
        face(9.0, p, None).iter().filter(|d| d.color == c).count()
    }

    #[test]
    fn it_blinks_winks_and_twitches() {
        let (mut shut, mut winks, mut twitch) = (0, 0, 0.0f32);
        for k in 0..1400 {
            let p = pose(k as f32 * 0.01, Dots::Ready, 0.0, None);
            shut += (p.open[0] < 0.2 && p.open[1] < 0.2) as u32;
            winks += (p.open[0] == 1.0 && p.open[1] < 0.2) as u32;
            twitch = twitch.max(p.hair.abs());
        }
        assert!(shut > 0 && winks > 0 && twitch > 0.1);
        assert!(lit(&Pose { open: [0.08, 0.08], ..STILL }, logo::CREAM) < lit(&STILL, logo::CREAM));
    }

    #[test]
    fn the_moustache_follows_the_voice_and_the_eyes_the_pointer() {
        let swing = |level| (0..100).map(|k| pose(k as f32 * 0.02, Dots::Listening, level, None).hair.abs()).fold(0.0, f32::max);
        assert!(swing(1.0) > 0.2 && swing(0.0) == 0.0);
        let p = pose(0.0, Dots::Ready, 0.0, Some((-500.0, 600.0)));
        assert!(p.look.0 < -2.0 && p.look.1 > 2.0);
    }

    #[test]
    fn the_face_stays_on_its_plate_and_off_the_words() {
        for hair in [-0.26, 0.0, 0.26] {
            let d = face(9.0, &Pose { look: (-7.0, 5.0), hair, ..STILL }, None);
            // the eyes, the nose and the moustache are all there
            assert!(d.len() > 150, "{} dots", d.len());
            assert!([logo::CREAM, logo::BROWN].iter().all(|c| d.iter().filter(|d| d.color == *c).count() > 50));
            assert!(d.iter().all(|d| d.at.0 > WORDS + 14.0 && d.at.0 < SIZE.0 && d.at.1 > 0.0 && d.at.1 < SIZE.1));
        }
        assert!(face(0.0, &STILL, None).is_empty());
    }
}
