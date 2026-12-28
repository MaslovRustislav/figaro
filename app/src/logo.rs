//! The program's icon: Figaro's face, with a cursor for a nose and a moustache.
//! It is drawn here, so every size comes from the same shapes.

type P = (f32, f32);

pub const ORANGE: [f32; 3] = [201.0, 72.0, 15.0];
pub const CREAM: [f32; 3] = [255.0, 247.0, 240.0];
pub const BROWN: [f32; 3] = [42.0, 18.0, 8.0];

/// The face lies on a square of 160 units with round corners; the icon's grid leaves
/// a margin around it.
pub const SIDE: f32 = 160.0;
const CORNER: f32 = 36.0;
const MARGIN: f32 = 100.0 / 1024.0;

pub const EYES: [P; 2] = [(43.0, 54.0), (117.0, 54.0)];
const EYE: f32 = 8.5;
const CURSOR: [P; 4] = [(68.0, 38.0), (68.0, 81.7), (80.5, 70.8), (99.2, 69.2)];
/// The cursor's corners are rounded by this much.
const CURSOR_ROUND: f32 = 3.0;
/// The moustache, from the dip in the middle around its left half: cubic curves, each
/// as two handles and an end. The right half mirrors it.
const MOUSTACHE: [[P; 3]; 5] = [
    [(68.0, 88.0), (48.0, 92.0), (40.0, 106.0)],
    [(34.0, 115.0), (24.0, 112.0), (19.0, 101.0)],
    [(16.0, 122.0), (38.0, 135.0), (62.0, 122.0)],
    [(72.0, 117.0), (78.0, 112.0), (80.0, 108.0)],
    [(80.0, 106.0), (80.0, 103.0), (80.0, 100.0)],
];

fn moustache() -> Vec<P> {
    let mut from = (80.0, 100.0);
    let mut out = vec![from];
    for [a, b, to] in MOUSTACHE {
        for k in 1..=40 {
            let t = k as f32 / 40.0;
            let u = 1.0 - t;
            let at = |p: fn(P) -> f32| u * u * u * p(from) + 3.0 * u * u * t * p(a) + 3.0 * u * t * t * p(b) + t * t * t * p(to);
            out.push((at(|p| p.0), at(|p| p.1)));
        }
        from = to;
    }
    out
}

fn inside(shape: &[P], (x, y): P) -> bool {
    let mut odd = false;
    for (k, a) in shape.iter().enumerate() {
        let b = shape[(k + 1) % shape.len()];
        if (a.1 > y) != (b.1 > y) && x < a.0 + (y - a.1) / (b.1 - a.1) * (b.0 - a.0) {
            odd = !odd;
        }
    }
    odd
}

fn near(shape: &[P], (x, y): P, r: f32) -> bool {
    shape.iter().enumerate().any(|(k, a)| {
        let b = shape[(k + 1) % shape.len()];
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let t = (((x - a.0) * dx + (y - a.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
        (x - a.0 - t * dx).hypot(y - a.1 - t * dy) <= r
    })
}

/// Is this in the left half of the moustache?
pub fn in_moustache(p: P) -> bool {
    static HALF: std::sync::OnceLock<Vec<P>> = std::sync::OnceLock::new();
    // asked many times a second, and a tenth of the points is as good at that size
    inside(HALF.get_or_init(|| moustache().into_iter().step_by(10).collect()), p)
}

pub fn in_nose(p: P) -> bool {
    p.1 > 34.0 && p.1 < 86.0 && (inside(&CURSOR, p) || near(&CURSOR, p, CURSOR_ROUND))
}

/// The icon at `n`×`n` pixels.
pub fn icon_image(n: u32) -> image::RgbaImage {
    const FINE: u32 = 4;
    let half = moustache();
    let colour = |p: P| -> Option<[f32; 3]> {
        let c = |v: f32| v.clamp(CORNER, SIDE - CORNER);
        if (p.0 - c(p.0)).hypot(p.1 - c(p.1)) > CORNER {
            return None;
        }
        // the left half and its mirror
        let folded = (p.0.min(SIDE - p.0), p.1);
        let hair = p.1 > 84.0 && p.1 < 132.0 && inside(&half, folded);
        let eye = || EYES.iter().any(|e| (p.0 - e.0).hypot(p.1 - e.1) <= EYE);
        Some(if hair {
            BROWN
        } else if eye() || in_nose(p) {
            CREAM
        } else {
            ORANGE
        })
    };
    let unit = SIDE / (n as f32 * (1.0 - 2.0 * MARGIN));
    let at = |v: u32, k: u32| (v as f32 + (k as f32 + 0.5) / FINE as f32 - n as f32 * MARGIN) * unit;
    image::RgbaImage::from_fn(n, n, |x, y| {
        let (mut sum, mut hits) = ([0.0f32; 3], 0.0f32);
        for c in (0..FINE * FINE).filter_map(|k| colour((at(x, k % FINE), at(y, k / FINE)))) {
            hits += 1.0;
            (0..3).for_each(|i| sum[i] += c[i]);
        }
        let of = |i: usize| if hits > 0.0 { (sum[i] / hits).round() as u8 } else { 0 };
        image::Rgba([of(0), of(1), of(2), (hits / (FINE * FINE) as f32 * 255.0).round() as u8])
    })
}
