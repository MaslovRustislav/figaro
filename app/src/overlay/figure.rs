//! Figaro's face at hand: the dots on a flat circle, and two see-through waves round it, as
//! round the button of a voice message. The waves follow the voice; the colour says how
//! things are: orange, violet while it thinks, amber with a question, green when a task is
//! done, red at a problem. Drawn in software, one picture for macOS and Windows; `pet` and
//! `pet_win` decide where it is and when it needs a new one.

use super::dots::Dots;
use super::face::{self, Pose};
use super::hand::SIZE;
use crate::logo;
use std::cell::RefCell;
use std::f32::consts::TAU;
use std::rc::Rc;

/// Room for the waves on every side of the circle, in points, with the circle `hand::SIZE` wide.
pub const PAD: f64 = 22.0;
/// The side of the picture.
pub const SIDE: f64 = SIZE + 2.0 * PAD;
const R: f32 = SIZE as f32 / 2.0;
const MIDDLE: f32 = SIDE as f32 / 2.0;

/// What flows from one state into the next: the colour, the waves and how restless the
/// circle itself is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flow {
    tint: V,
    /// How far out the waves go, how uneven their edge is, how solid they are, 0..1.
    out: f32,
    uneven: f32,
    solid: f32,
    /// By how many points the edge of the circle bends.
    bend: f32,
}

impl Flow {
    /// Where `look` leads to, `since` seconds after it began.
    pub fn of(look: Dots, since: f32, level: f32, warm: f32) -> Flow {
        let (out, uneven, solid, bend) = match look {
            Dots::Listening => (6.0 + 13.0 * level, 0.18 + 0.14 * level, 1.0, 1.2 + 2.4 * level),
            Dots::Thinking | Dots::Working => (8.0, 0.3, 1.0, 1.7),
            Dots::Question => (7.5 + 2.5 * (since * TAU / 1.6).sin(), 0.15, 1.0, 1.2),
            Dots::Done => {
                let k = (since / 1.4).min(1.0);
                (6.0 + 13.0 * k, 0.15, 1.0 - k, 1.5 * (1.0 - k))
            }
            Dots::Problem => (7.0, 0.25, 1.0, 1.7),
            // it is alive at rest too: slow breaths, deeper under the pointer
            Dots::Ready => (8.5 + 2.0 * (since * TAU / 3.4).sin() + 2.0 * warm, 0.3, 0.8 + 0.2 * warm, 1.7),
            Dots::Off => (7.0, 0.25, 0.5 * warm, warm),
        };
        Flow { tint: tint(look), out, uneven, solid, bend }
    }

    /// A step to `to`, `k` of what is left; from close by right to the end.
    pub fn toward(self, to: Flow, k: f32) -> Flow {
        let go = |a: f32, b: f32| if (b - a).abs() < 0.01 { b } else { a + (b - a) * k };
        Flow { tint: std::array::from_fn(|i| go(self.tint[i], to.tint[i])), out: go(self.out, to.out), uneven: go(self.uneven, to.uneven), solid: go(self.solid, to.solid), bend: go(self.bend, to.bend) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Figure {
    pub look: Dots,
    /// Seconds since this look began, and since it was made.
    pub since: f32,
    pub t: f32,
    pub flow: Flow,
    pub pose: Pose,
    /// How much of the room for the waves there is, 0..1: less beside words.
    pub room: f32,
}

impl Figure {
    /// The same as far as the eye can tell, so that at rest nothing is drawn anew.
    pub fn rounded(mut self) -> Figure {
        let to = |v: f32, n: f32| (v * n).round() / n;
        self.pose.look = (to(self.pose.look.0, 2.0), to(self.pose.look.1, 2.0));
        self.room = to(self.room, 20.0);
        let f = &mut self.flow;
        f.tint = f.tint.map(|v| to(v, 255.0));
        if f.solid == 0.0 {
            (f.out, f.uneven) = (0.0, 0.0);
            if f.bend == 0.0 {
                self.t = 0.0;
            }
        }
        if self.shift() == (0.0, 0.0) {
            self.since = 100.0;
        }
        self
    }

    /// Where the circle is beside its place: it hops when a task is done and shakes its head
    /// at a problem.
    fn shift(&self) -> (f32, f32) {
        let s = self.since;
        match self.look {
            Dots::Done if s < 0.9 => (0.0, -7.0 * (s / 0.45 * std::f32::consts::PI).sin().abs() * (1.0 - s / 0.9)),
            Dots::Problem if s < 0.6 => (4.0 * (s * TAU * 5.0).sin() * (1.0 - s / 0.6), 0.0),
            _ => (0.0, 0.0),
        }
    }

    /// How far from the true circle an edge is, all the way round: of the circle itself (0),
    /// of the near wave (1) and of the far one (2). Each goes its own way and pace, so that
    /// they never move as one.
    fn edge(&self, of: usize) -> [f32; AROUND] {
        let f = &self.flow;
        let room = 0.25 + 0.75 * self.room;
        let (far, depth, t) = [(0.0, f.bend, 1.3 * self.t + 4.0), (0.5 * f.out, 0.5 * f.out * f.uneven, 2.0 - 0.8 * self.t), (f.out, f.out * f.uneven, self.t)][of];
        std::array::from_fn(|i| {
            let a = i as f32 / AROUND as f32 * TAU;
            let bend = 0.5 * (2.0 * a + 1.7 * t).sin() + 0.3 * (3.0 * a - 2.3 * t).sin() + 0.2 * (5.0 * a + 1.1 * t).sin();
            ((far + depth * bend) * room).min(PAD as f32 - 1.0)
        })
    }
}

/// Into how many parts the edge of a wave is divided.
const AROUND: usize = 180;

/// The colour of the circle and its waves.
fn tint(look: Dots) -> V {
    match look {
        Dots::Ready | Dots::Listening | Dots::Working => logo::ORANGE.map(|v| v / 255.0),
        Dots::Thinking => hex(0x7350D8),
        Dots::Question => hex(0xC98208),
        Dots::Done => hex(0x2B9A5E),
        Dots::Problem => hex(0xD4364A),
        Dots::Off => hex(0x6A6A6E),
    }
}

type V = [f32; 3];

fn hex(c: u32) -> V {
    [16, 8, 0].map(|s| ((c >> s) & 255) as f32 / 255.0)
}

fn smooth(from: f32, to: f32, v: f32) -> f32 {
    let t = ((v - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A picture that colours are laid on from the back to the front, premultiplied.
struct Sheet {
    n: usize,
    scale: f32,
    px: Vec<[f32; 4]>,
}

impl Sheet {
    fn put(&mut self, at: usize, c: V, a: f32) {
        let p = &mut self.px[at];
        let a = a.clamp(0.0, 1.0);
        (0..3).for_each(|i| p[i] = c[i] * a + p[i] * (1.0 - a));
        p[3] = a + p[3] * (1.0 - a);
    }

    /// A round spot; `soft`: over how many points its edge fades.
    fn spot(&mut self, (x, y): (f32, f32), r: f32, soft: f32, c: V, a: f32) {
        let (k, n, reach) = (self.scale, self.n, r + soft);
        let range = |v: f32| ((v - reach) * k).floor().max(0.0) as usize..(((v + reach) * k).ceil().max(0.0) as usize).min(n);
        for j in range(y) {
            for i in range(x) {
                let d = ((i as f32 + 0.5) / k - x).hypot((j as f32 + 0.5) / k - y);
                let lit = ((r + soft / 2.0 - d) / soft).clamp(0.0, 1.0);
                if lit > 0.0 {
                    self.put(j * n + i, c, a * lit);
                }
            }
        }
    }
}

/// Where a pixel is: how far outside the true circle and outside its shadow, and at which
/// part of the edge.
struct Spoke {
    out: f32,
    under: f32,
    k: f32,
}

/// The same for every picture of one size until the circle hops, so it is worked out once.
struct Round {
    of: (usize, f32, (f32, f32)),
    spokes: Vec<Spoke>,
}

impl Round {
    fn of(n: usize, scale: f32, middle: (f32, f32)) -> Rc<Round> {
        thread_local!(static LAST: RefCell<Option<Rc<Round>>> = const { RefCell::new(None) });
        LAST.with_borrow_mut(|last| match last {
            Some(r) if r.of == (n, scale, middle) => r.clone(),
            _ => {
                let spoke = |at: usize| {
                    let (x, y) = (((at % n) as f32 + 0.5) / scale - middle.0, ((at / n) as f32 + 0.5) / scale - middle.1);
                    Spoke { out: x.hypot(y) - R, under: x.hypot(y - 2.0) - R, k: (y.atan2(x) / TAU).rem_euclid(1.0) * AROUND as f32 }
                };
                last.insert(Rc::new(Round { of: (n, scale, middle), spokes: (0..n * n).map(spoke).collect() })).clone()
            }
        })
    }
}

/// The figure at `scale` pixels a point: a square picture, premultiplied RGBA, rows from
/// the top.
pub fn render(f: &Figure, scale: f32) -> (usize, usize, Vec<u8>) {
    let n = (SIDE as f32 * scale).round() as usize;
    let mut s = Sheet { n, scale, px: vec![[0.0; 4]; n * n] };
    let edge = 1.0 / scale;
    let shift = f.shift();
    let middle = (MIDDLE + shift.0, MIDDLE + shift.1);
    let round = Round::of(n, scale, middle);
    let (own, near, far, solid) = (f.edge(0), f.edge(1), f.edge(2), f.flow.solid);
    for j in 0..n {
        for i in 0..n {
            let at = j * n + i;
            let Spoke { out, under, k } = round.spokes[at];
            if out > PAD as f32 {
                continue;
            }
            // the shadow under it
            s.put(at, [0.0; 3], (0.3 - 0.18 * solid) * (1.0 - smooth(-3.0, 8.0, under)));
            let (a, b, part) = (k as usize % AROUND, (k as usize + 1) % AROUND, k.fract());
            let of = |edge: &[f32; AROUND]| edge[a] + (edge[b] - edge[a]) * part;
            for (edge, from, to) in [(&far, 0.5, 0.1), (&near, 0.5, 0.2)] {
                // the farther from the circle, the thinner it is
                let end = of(edge);
                let way = (out / end.max(0.1)).clamp(0.0, 1.0);
                s.put(at, f.flow.tint, (from + (to - from) * way) * solid * (0.5 + (end - out) * scale).clamp(0.0, 1.0));
            }
            s.put(at, f.flow.tint, 0.5 + (of(&own) - out) * scale);
        }
    }

    for d in face::face(f32::MAX, &f.pose, None) {
        let at = (middle.0 + (d.at.0 - face::MIDDLE.0) * 0.5, middle.1 + (d.at.1 - face::MIDDLE.1) * 0.5);
        s.spot(at, d.r * 0.5, edge, d.color.map(|v| v / 255.0), 1.0);
    }

    let out = s.px.iter().flatten().map(|v| (v * 255.0).round() as u8).collect();
    (n, n, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn figure(look: Dots) -> Figure {
        Figure { look, since: 0.3, t: 0.4, flow: Flow::of(look, 0.3, 0.0, 0.0), pose: face::STILL, room: 1.0 }
    }

    fn alpha(f: &Figure, x: f32, y: f32) -> u8 {
        let (n, _, px) = render(f, 1.0);
        px[(y as usize * n + x as usize) * 4 + 3]
    }

    #[test]
    fn the_circle_is_solid_and_the_corners_are_clear() {
        for (look, name) in Dots::ALL {
            let f = figure(look);
            assert_eq!(alpha(&f, MIDDLE, MIDDLE), 255, "{name}");
            assert!(alpha(&f, 1.0, 1.0) < 12, "{name}");
        }
    }

    #[test]
    fn the_waves_follow_the_voice_and_it_breathes_at_rest() {
        let sum = |level| Figure { flow: Flow::of(Dots::Listening, 0.3, level, 0.0), ..figure(Dots::Listening) }.edge(2).iter().sum::<f32>();
        assert!(sum(1.0) > 1.6 * sum(0.0));
        let rest = |t| Figure { t, since: t, flow: Flow::of(Dots::Ready, t, 0.0, 0.0), ..figure(Dots::Ready) }.rounded();
        assert_ne!(rest(1.0).edge(0), rest(1.5).edge(0), "the circle itself");
        assert_ne!(rest(1.0).edge(2), rest(1.5).edge(2), "and its waves");
        assert!(alpha(&rest(1.0), MIDDLE + R + 4.0, MIDDLE) > 60, "which are seen");
        // turned off it is still, and then nothing is drawn anew
        let off = |t| Figure { t, since: t, flow: Flow::of(Dots::Off, t, 0.0, 0.0), ..figure(Dots::Off) }.rounded();
        assert_eq!(off(1.0), off(7.0));
        assert_ne!(Figure { t: 1.0, ..figure(Dots::Thinking) }.rounded(), Figure { t: 2.0, ..figure(Dots::Thinking) }.rounded());
    }

    #[test]
    fn one_state_flows_into_the_next_and_gets_there() {
        let to = Flow::of(Dots::Done, 9.0, 0.0, 0.0);
        let mut f = Flow::of(Dots::Listening, 1.0, 1.0, 0.0);
        for _ in 0..80 {
            f = f.toward(to, 0.2);
        }
        assert_eq!(f, to);
    }
}
