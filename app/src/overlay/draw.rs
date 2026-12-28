//! The agent's cursor drawn in software: a graphite drop with a grid of dots in
//! it, kin to the dictation indicator's pill, plus rings and glyphs, as signed
//! distance fields. The dots carry the state: a wave while it listens, a comet
//! going round while it thinks. No graphics API: the overlay hands the
//! pixels to a layer, the snapshot writes them to a PNG, and tests can look at them.
//!
//! Coordinates are points with the origin at the top left; `CURSOR` is where the
//! system pointer's hotspot is. The drop sits below and to the right of it, its
//! tip towards the pointer, so the arrow itself stays visible.

/// Canvas size in points.
pub const W: f32 = 108.0;
pub const H: f32 = 108.0;
/// The pointer's hotspot on the canvas.
pub const CURSOR: (f32, f32) = (26.0, 26.0);
/// Centre and radius of the drop's round part.
pub const BODY: (f32, f32) = (56.0, 56.0);
pub const BODY_R: f32 = 14.0;
/// The drop's tip.
const TIP: (f32, f32) = (36.0, 36.0);
const TIP_R: f32 = 1.6;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Look {
    /// Follows your cursor.
    Idle,
    /// Rings follow your voice.
    Listening,
    /// Shimmers while it plans.
    Thinking,
    /// Flies to the spot and acts.
    Working,
    /// Amber and still: you are in charge.
    Paused,
    /// Shakes once, with a plain message.
    Error,
    /// Landed and checked.
    Done,
}

impl Look {
    #[cfg(test)]
    pub const ALL: [Look; 7] = [Look::Idle, Look::Listening, Look::Thinking, Look::Working, Look::Paused, Look::Error, Look::Done];

    /// Whether the picture changes with time (the overlay redraws only then).
    pub fn animated(self, phase_t: f32, click_age: Option<f32>) -> bool {
        if click_age.is_some_and(|a| a < CLICK_RING_S) {
            return true;
        }
        match self {
            Look::Listening | Look::Thinking => true,
            Look::Error => phase_t < SHAKE_S,
            Look::Done => phase_t < 0.6,
            Look::Idle | Look::Paused | Look::Working => false,
        }
    }
}

const SHAKE_S: f32 = 0.5;
pub const CLICK_RING_S: f32 = 0.6;

/// What to draw: the look, seconds since it began, seconds since the last click.
#[derive(Clone, Copy, Debug)]
pub struct Scene {
    pub look: Look,
    pub phase_t: f32,
    pub click_age: Option<f32>,
    /// 0..1, for fading in and out.
    pub opacity: f32,
    /// Draw the agent's own arrow at `CURSOR`: the drop is away from the system pointer.
    pub arrow: bool,
}

#[derive(Clone, Copy)]
struct Rgb(f32, f32, f32);

fn hex(c: u32) -> Rgb {
    Rgb(((c >> 16) & 255) as f32 / 255.0, ((c >> 8) & 255) as f32 / 255.0, (c & 255) as f32 / 255.0)
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    Rgb(a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t, a.2 + (b.2 - a.2) * t)
}

/// Light and dark ends of the drop's body: graphite, lit from the top left.
const BODY_LIGHT: u32 = 0x48484C;
const BODY_DARK: u32 = 0x0C0C0E;
/// Rings around the drop: a mid grey reads on light and dark screens alike.
const RING: u32 = 0x8E8E93;
/// Colour of the dots and the glyph, by look.
fn accent(look: Look) -> Rgb {
    match look {
        Look::Paused => hex(0xFFC14D),
        Look::Error => hex(0xFF5C7A),
        _ => hex(0xF4F4F6),
    }
}

/// Distance between the dots and their radius, in points (the pill's are 2.6).
const PITCH: f32 = 3.4;
const DOT_R: f32 = 0.85;
/// Dots stay this far inside the body's edge.
const DOT_FIELD: f32 = BODY_R - 2.6;

/// How lit the dot at `(dx, dy)` from the body's centre is, 0..1.
fn dot_light(look: Look, t: f32, dx: f32, dy: f32, click_age: Option<f32>) -> f32 {
    use std::f32::consts::TAU;
    let r = len(dx, dy);
    match look {
        Look::Idle => 0.30 - r * 0.012,
        // waves of voice running out from the centre
        Look::Listening => {
            let mut b: f32 = 0.16;
            for k in 0..2 {
                let front = ((t / 1.1) + k as f32 * 0.5).fract() * (DOT_FIELD + 3.0);
                b = b.max((1.0 - (r - front).abs() / 2.6).clamp(0.0, 1.0));
            }
            b
        }
        // a comet going round, its tail fading behind it
        Look::Thinking => {
            let head = (t / 1.25).fract() * TAU;
            let behind = (head - dy.atan2(dx)).rem_euclid(TAU);
            let tail = (-behind * 1.1).exp();
            let near_rim = (1.0 - ((r - 6.0).abs() / 6.0)).clamp(0.25, 1.0);
            0.12 + 0.88 * tail * near_rim
        }
        // all lit, flashing out from the middle on a click
        Look::Working => {
            let flash = click_age.filter(|a| *a < CLICK_RING_S).map(|a| (1.0 - (r - a / CLICK_RING_S * DOT_FIELD).abs() / 2.5).clamp(0.0, 1.0)).unwrap_or(0.0);
            (0.62 - r * 0.02).max(flash)
        }
        // the glyph says it; the dots only tint the body
        Look::Paused | Look::Error | Look::Done => 0.14,
    }
}

const GREEN: u32 = 0x34C27A;

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn len(x: f32, y: f32) -> f32 {
    (x * x + y * y).sqrt()
}

/// Distance to the drop: a capsule whose radius grows from the tip to the body
/// (Inigo Quilez's uneven capsule, laid along the tip–body axis).
fn drop_sdf(px: f32, py: f32) -> f32 {
    let (ax, ay) = (TIP.0 - BODY.0, TIP.1 - BODY.1);
    let h = len(ax, ay);
    let (ux, uy) = (ax / h, ay / h);
    // into the capsule's frame: y along the axis from the body towards the tip
    let (dx, dy) = (px - BODY.0, py - BODY.1);
    let y = dx * ux + dy * uy;
    let x = (dx * -uy + dy * ux).abs();
    let (r1, r2) = (BODY_R, TIP_R);
    let b = (r1 - r2) / h;
    let a = (1.0 - b * b).sqrt();
    let k = -x * b + y * a; // dot((-b, a), (x, y)) with q = (x, y)
    if k < 0.0 {
        return len(x, y) - r1;
    }
    if k > a * h {
        return len(x, y - h) - r2;
    }
    x * a + y * b - r1
}

/// Distance to a segment of half-width `w`.
fn segment(px: f32, py: f32, a: (f32, f32), b: (f32, f32), w: f32) -> f32 {
    let (pax, pay) = (px - a.0, py - a.1);
    let (bax, bay) = (b.0 - a.0, b.1 - a.1);
    let h = ((pax * bax + pay * bay) / (bax * bax + bay * bay)).clamp(0.0, 1.0);
    len(pax - bax * h, pay - bay * h) - w
}

fn glyph_sdf(look: Look, px: f32, py: f32) -> Option<f32> {
    let (cx, cy) = BODY;
    match look {
        Look::Paused => Some(
            segment(px, py, (cx - 3.2, cy - 5.0), (cx - 3.2, cy + 5.0), 1.6).min(segment(px, py, (cx + 3.2, cy - 5.0), (cx + 3.2, cy + 5.0), 1.6)),
        ),
        Look::Error => Some(segment(px, py, (cx, cy - 6.5), (cx, cy + 1.5), 1.6).min(len(px - cx, py - (cy + 5.6)) - 1.8)),
        Look::Done => Some(segment(px, py, (cx - 5.5, cy + 0.2), (cx - 1.6, cy + 4.2), 1.6).min(segment(px, py, (cx - 1.6, cy + 4.2), (cx + 5.8, cy - 4.4), 1.6))),
        _ => None,
    }
}

/// Signed distance to the arrow of a pointer with its hotspot at `CURSOR`.
fn arrow_sdf(px: f32, py: f32) -> f32 {
    const P: [(f32, f32); 7] = [(0.0, 0.0), (0.0, 16.0), (3.7, 12.6), (6.1, 18.2), (8.6, 17.1), (6.2, 11.6), (11.2, 11.6)];
    let (x, y) = (px - CURSOR.0, py - CURSOR.1);
    let (mut d, mut inside) = (f32::MAX, false);
    let mut b = P[P.len() - 1];
    for a in P {
        d = d.min(segment(x, y, a, b, 0.0));
        if (a.1 > y) != (b.1 > y) && x < (b.0 - a.0) * (y - a.1) / (b.1 - a.1) + a.0 {
            inside = !inside;
        }
        b = a;
    }
    if inside { -d } else { d }
}

/// Premultiplied colour accumulated back to front.
#[derive(Clone, Copy, Default)]
struct Px {
    r: f32,
    g: f32,
    b: f32,
    a: f32,
}

impl Px {
    fn over(&mut self, c: Rgb, alpha: f32) {
        let a = alpha.clamp(0.0, 1.0);
        if a <= 0.0 {
            return;
        }
        self.r = c.0 * a + self.r * (1.0 - a);
        self.g = c.1 * a + self.g * (1.0 - a);
        self.b = c.2 * a + self.b * (1.0 - a);
        self.a = a + self.a * (1.0 - a);
    }
}

/// Coverage of the inside of a distance field, one pixel of antialiasing.
fn cover(d: f32, px_per_pt: f32) -> f32 {
    (0.5 - d * px_per_pt).clamp(0.0, 1.0)
}

/// A ring of radius `r` and half-width `w` around `c`.
fn ring(px: f32, py: f32, c: (f32, f32), r: f32, w: f32) -> f32 {
    (len(px - c.0, py - c.1) - r).abs() - w
}

/// Draws the scene at `scale` pixels per point. Returns width, height and
/// premultiplied RGBA bytes, rows from the top.
pub fn render(scene: Scene, scale: f32) -> (usize, usize, Vec<u8>) {
    let (wpx, hpx) = ((W * scale).round() as usize, (H * scale).round() as usize);
    let mut out = vec![0u8; wpx * hpx * 4];
    let look = scene.look;
    let t = scene.phase_t.max(0.0);
    let (light, dark) = (hex(BODY_LIGHT), hex(BODY_DARK));
    let ink = accent(look);
    let ring_c = hex(RING);
    // one horizontal shake for an error, fading out
    let shake = if look == Look::Error && t < SHAKE_S {
        let k = 1.0 - t / SHAKE_S;
        (t * std::f32::consts::TAU * 7.0).sin() * 3.5 * k
    } else {
        0.0
    };
    let white = Rgb(1.0, 1.0, 1.0);
    for j in 0..hpx {
        for i in 0..wpx {
            let px = (i as f32 + 0.5) / scale;
            let py = (j as f32 + 0.5) / scale;
            let mut p = Px::default();

            // rings behind the drop
            match look {
                Look::Listening => {
                    for k in 0..3 {
                        let ph = ((t / 1.6) + k as f32 / 3.0).fract();
                        let r = BODY_R + 2.0 + ph * 20.0;
                        let a = (1.0 - ph) * 0.55;
                        p.over(ring_c, cover(ring(px, py, BODY, r, 0.9), scale) * a);
                    }
                }
                Look::Done => {
                    let grow = smoothstep(0.0, 0.6, t);
                    let r = BODY_R + 3.0 + grow * 4.0;
                    p.over(hex(GREEN), cover(ring(px, py, BODY, r, 0.9), scale) * 0.75);
                    p.over(hex(GREEN), cover(ring(px, py, BODY, r + 5.0, 0.7), scale) * 0.35 * grow);
                }
                _ => {}
            }
            // the ring of a click, dark under light so it reads on any screen
            if let Some(age) = scene.click_age.filter(|a| *a < CLICK_RING_S) {
                let k = age / CLICK_RING_S;
                let r = 3.0 + k * 19.0;
                p.over(dark, cover(ring(px, py, CURSOR, r, 2.2), scale) * (1.0 - k) * 0.55);
                p.over(ink, cover(ring(px, py, CURSOR, r, 1.2), scale) * (1.0 - k));
            }

            let (qx, qy) = (px - shake, py);
            let d = drop_sdf(qx, qy);
            // soft shadow, a little below
            let ds = drop_sdf(qx, qy - 1.5);
            p.over(Rgb(0.0, 0.0, 0.0), (1.0 - smoothstep(-1.0, 5.0, ds)) * 0.28);
            // a faint glow of the dots' colour while it is busy
            if matches!(look, Look::Thinking | Look::Working | Look::Listening) {
                p.over(ink, (1.0 - smoothstep(0.0, 8.0, d)) * 0.16);
            }
            // light rim so the dark drop reads on dark screens
            p.over(hex(0xD8D8DC), cover(d - 1.3, scale));
            // the body: lit from the top left
            let lx = (qx - (BODY.0 - 9.0)) / 26.0;
            let ly = (qy - (BODY.1 - 9.0)) / 26.0;
            p.over(mix(light, dark, len(lx, ly)), cover(d, scale));
            // the grid of dots, inside the round part
            let (gx, gy) = (((qx - BODY.0) / PITCH).round() * PITCH, ((qy - BODY.1) / PITCH).round() * PITCH);
            if len(gx, gy) <= DOT_FIELD {
                let lit = dot_light(look, t, gx, gy, scene.click_age).clamp(0.0, 1.0);
                let dot = cover(len(qx - BODY.0 - gx, qy - BODY.1 - gy) - DOT_R * (0.8 + 0.35 * lit), scale);
                p.over(ink, dot * (0.12 + 0.88 * lit));
            }
            // a soft gloss at the top left
            let hl = len((qx - (BODY.0 - 5.5)) / 5.0, (qy - (BODY.1 - 6.5)) / 3.0) - 1.0;
            p.over(white, cover(hl * 2.6, scale) * 0.10 * cover(d + 1.0, scale));
            // glyph: a dark halo, then the sign in the state's colour (white on green for done)
            if let Some(g) = glyph_sdf(look, qx, qy) {
                p.over(dark, cover(g - 1.2, scale) * 0.85);
                p.over(if look == Look::Done { hex(GREEN) } else { ink }, cover(g, scale));
            }

            if scene.arrow {
                let d = arrow_sdf(px, py);
                p.over(hex(0xF4F4F6), cover(d - 1.4, scale));
                p.over(dark, cover(d, scale));
            }

            let a = p.a * scene.opacity.clamp(0.0, 1.0);
            let k = scene.opacity.clamp(0.0, 1.0);
            let o = (j * wpx + i) * 4;
            out[o] = (p.r * k * 255.0).round() as u8;
            out[o + 1] = (p.g * k * 255.0).round() as u8;
            out[o + 2] = (p.b * k * 255.0).round() as u8;
            out[o + 3] = (a * 255.0).round() as u8;
        }
    }
    (wpx, hpx, out)
}

/// Premultiplied to straight alpha, for PNG and the window's pictures.
pub fn unpremultiply(rgba: &mut [u8]) {
    for p in rgba.chunks_exact_mut(4) {
        let a = p[3] as u32;
        if a > 0 && a < 255 {
            for c in &mut p[..3] {
                *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alpha_at(s: Scene, x: f32, y: f32) -> u8 {
        let (w, _, px) = render(s, 1.0);
        px[(y as usize * w + x as usize) * 4 + 3]
    }

    fn scene(look: Look) -> Scene {
        Scene { look, phase_t: 1.0, click_age: None, opacity: 1.0, arrow: false }
    }

    #[test]
    fn drop_is_solid_in_the_body_and_clear_at_the_hotspot() {
        for look in Look::ALL {
            assert_eq!(alpha_at(scene(look), BODY.0, BODY.1), 255, "{:?}", look);
            // the pointer's own arrow must stay visible
            assert!(alpha_at(scene(look), CURSOR.0, CURSOR.1) < 40, "{:?}", look);
        }
        assert_eq!(alpha_at(scene(Look::Idle), 2.0, 90.0), 0);
    }

    #[test]
    fn colours_tell_the_states_apart() {
        // the mean colour of the round part, glyph and dots included
        let mean = |look| {
            let (w, _, px) = render(scene(look), 2.0);
            let (mut sum, mut n) = ([0u32; 3], 0u32);
            for y in 0..(H * 2.0) as usize {
                for x in 0..w {
                    if len(x as f32 / 2.0 - BODY.0, y as f32 / 2.0 - BODY.1) < BODY_R - 1.0 {
                        let o = (y * w + x) * 4;
                        for c in 0..3 {
                            sum[c] += px[o + c] as u32;
                        }
                        n += 1;
                    }
                }
            }
            sum.map(|s| s / n)
        };
        let [r, g, b] = mean(Look::Idle);
        assert!(r < 90 && r.abs_diff(b) < 12, "idle is graphite: {:?}", (r, g, b));
        let [r, g, b] = mean(Look::Paused);
        assert!(r > b + 15 && g > b + 8, "paused is amber: {:?}", (r, g, b));
        let [r, g, b] = mean(Look::Error);
        assert!(r > g + 15 && b > g, "error is crimson: {:?}", (r, g, b));
        let [r, g, b] = mean(Look::Done);
        assert!(g > r + 10, "done is green: {:?}", (r, g, b));
    }

    #[test]
    fn away_from_the_pointer_it_has_an_arrow_and_a_click_a_ring() {
        let s = Scene { arrow: true, ..scene(Look::Working) };
        assert!(alpha_at(s, CURSOR.0 + 2.0, CURSOR.1 + 8.0) > 250);
        // a third of the way the ring is about 9 points out, whatever the look
        let s = Scene { click_age: Some(CLICK_RING_S / 3.0), ..scene(Look::Done) };
        assert!(alpha_at(s, CURSOR.0 - 9.3, CURSOR.1) > 100);
    }

    #[test]
    fn faded_out_is_empty() {
        let s = Scene { opacity: 0.0, ..scene(Look::Idle) };
        let (_, _, px) = render(s, 1.0);
        assert!(px.iter().all(|&b| b == 0));
    }
}
