//! Frames: every grab gets a `frame_id` and a monotonic capture time. Only the
//! latest full frame is kept — last frame wins, nobody gets a queue of frames.
//! A short history
//! of small tile signatures stays, so a command's decision frame can be compared
//! with the current one.

use super::{Clock, Rect};
use crate::exec::PictureMap;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// Tile side in picture pixels (a 1024-px picture of a Retina display gives
/// roughly 30-point tiles).
pub const TILE_PX: u32 = 16;
/// Tile signatures kept for decision frames (about 60 s at 15 fps).
pub const HISTORY: usize = 900;

/// Per-tile signature: mean brightness of the four quadrants.
#[derive(Clone, Debug)]
pub struct TileGrid {
    pub cols: u32,
    pub rows: u32,
    pub w: u32,
    pub h: u32,
    pub q: Vec<[u8; 4]>,
}

impl TileGrid {
    pub fn from_rgb(img: &image::RgbImage) -> Self {
        let (w, h) = img.dimensions();
        let cols = w.div_ceil(TILE_PX);
        let rows = h.div_ceil(TILE_PX);
        let n = (cols * rows) as usize;
        let mut sum = vec![[0u32; 4]; n];
        let mut cnt = vec![[0u32; 4]; n];
        let half = TILE_PX / 2;
        let raw = img.as_raw();
        for y in 0..h {
            let tr = y / TILE_PX;
            let qy = if y % TILE_PX >= half { 2 } else { 0 };
            let row = (y * w * 3) as usize;
            for x in 0..w {
                let i = row + (x * 3) as usize;
                let g = (raw[i] as u32 * 77 + raw[i + 1] as u32 * 150 + raw[i + 2] as u32 * 29) >> 8;
                let t = (tr * cols + x / TILE_PX) as usize;
                let qd = qy + if x % TILE_PX >= half { 1 } else { 0 };
                sum[t][qd] += g;
                cnt[t][qd] += 1;
            }
        }
        let q = sum
            .iter()
            .zip(cnt.iter())
            .map(|(s, c)| {
                let mut o = [0u8; 4];
                for k in 0..4 {
                    o[k] = s[k].checked_div(c[k]).unwrap_or(0) as u8;
                }
                o
            })
            .collect();
        TileGrid { cols, rows, w, h, q }
    }

    pub fn len(&self) -> usize {
        self.q.len()
    }

    /// Which tiles differ by more than `thr` (0..255) in any quadrant; `None`
    /// when the grids have different shapes (display changed).
    pub fn diff(&self, o: &TileGrid, thr: u8) -> Option<Vec<bool>> {
        if self.cols != o.cols || self.rows != o.rows {
            return None;
        }
        Some(
            self.q
                .iter()
                .zip(o.q.iter())
                .map(|(a, b)| (0..4).any(|k| a[k].abs_diff(b[k]) > thr))
                .collect(),
        )
    }

    pub fn tile_differs(&self, o: &TileGrid, i: usize, thr: u8) -> bool {
        match (self.q.get(i), o.q.get(i)) {
            (Some(a), Some(b)) => (0..4).any(|k| a[k].abs_diff(b[k]) > thr),
            _ => true,
        }
    }

    /// Tile `i` in picture pixels.
    pub fn tile_px(&self, i: usize) -> (f64, f64, f64, f64) {
        let c = (i as u32) % self.cols;
        let r = (i as u32) / self.cols;
        let x0 = (c * TILE_PX) as f64;
        let y0 = (r * TILE_PX) as f64;
        (x0, y0, ((c + 1) * TILE_PX).min(self.w) as f64, ((r + 1) * TILE_PX).min(self.h) as f64)
    }
}

/// What a frame is, without its pixels.
#[derive(Debug)]
pub struct FrameMeta {
    pub id: u64,
    pub captured_us: u64,
    pub map: PictureMap,
    pub cursor_pt: (f64, f64),
    pub tiles: TileGrid,
}

impl FrameMeta {
    pub fn tile_rect(&self, i: usize) -> Rect {
        let (x0, y0, x1, y1) = self.tiles.tile_px(i);
        let a = self.map.to_points(x0, y0);
        let b = self.map.to_points(x1, y1);
        Rect::new(a.0, a.1, b.0, b.1)
    }
    pub fn display_rect(&self) -> Rect {
        let m = &self.map;
        Rect::new(m.origin.0, m.origin.1, m.origin.0 + m.size_pts.0, m.origin.1 + m.size_pts.1)
    }
    pub fn px_rect_to_points(&self, r: [f64; 4]) -> Rect {
        let a = self.map.to_points(r[0], r[1]);
        let b = self.map.to_points(r[2], r[3]);
        Rect::new(a.0, a.1, b.0, b.1)
    }
    pub fn points_to_px(&self, r: &Rect) -> [f64; 4] {
        let a = self.map.to_picture(r.x0, r.y0);
        let b = self.map.to_picture(r.x1, r.y1);
        [a.0.round(), a.1.round(), b.0.round(), b.1.round()]
    }
    pub fn same_display(&self, o: &FrameMeta) -> bool {
        let (a, b) = (&self.map, &o.map);
        (a.origin.0 - b.origin.0).abs() < 0.5
            && (a.origin.1 - b.origin.1).abs() < 0.5
            && (a.size_pts.0 - b.size_pts.0).abs() < 0.5
            && (a.size_pts.1 - b.size_pts.1).abs() < 0.5
            && self.tiles.cols == o.tiles.cols
            && self.tiles.rows == o.tiles.rows
    }
}

#[derive(Clone)]
pub struct Frame {
    pub meta: Arc<FrameMeta>,
    pub rgb: Arc<image::RgbImage>,
}

pub struct Grab {
    pub rgb: image::RgbImage,
    pub map: PictureMap,
    pub cursor_pt: (f64, f64),
}

pub trait FrameSource: Send {
    fn grab(&mut self) -> Result<Grab, String>;
    /// A part of the screen (desktop points) at full sharpness.
    fn part(&mut self, _area: &Rect) -> Result<image::RgbImage, String> {
        Err("this screen has no closer look".into())
    }
}

/// The longest side of an enlarged part: a bigger picture is reduced before the model sees it.
const PART_MOST: u32 = 1536;

/// An enlarged part, of a size the model sees well: small ones are drawn bigger (at
/// most 3 times), large ones reduced.
pub fn fit_part(img: image::RgbImage) -> image::RgbImage {
    let long = img.width().max(img.height()).max(1);
    let k = (PART_MOST as f64 / long as f64).min(3.0);
    if (0.95..1.05).contains(&k) {
        return img;
    }
    let side = |v: u32| ((v as f64 * k).round() as u32).max(1);
    image::imageops::resize(&img, side(img.width()), side(img.height()), image::imageops::FilterType::CatmullRom)
}

/// `[x0, y0, x1, y1]` in pixels of a `w`×`h` picture, put in order, cut to the picture and
/// no smaller than 16 px. None: nothing of it is there.
pub fn part_of(a: [f64; 4], w: f64, h: f64) -> Option<[f64; 4]> {
    if a.iter().any(|v| !v.is_finite()) {
        return None;
    }
    let (x0, x1) = (a[0].min(a[2]).max(0.0), a[0].max(a[2]).min(w));
    let (y0, y1) = (a[1].min(a[3]).max(0.0), a[1].max(a[3]).min(h));
    (x1 - x0 >= 16.0 && y1 - y0 >= 16.0).then_some([x0, y0, x1, y1])
}

/// The capture only shrinks by whole steps (a 1920-px display stays 1920, a 2880-px one
/// becomes 1440), so a picture still wider than `max_w` by more than a few percent is resized
/// to exactly `max_w`: the planner gets the same number of image tokens on every display.
pub fn fit_width(rgb: image::RgbImage, max_w: u32) -> image::RgbImage {
    let (w, h) = rgb.dimensions();
    if max_w == 0 || w <= max_w + max_w / 16 {
        return rgb;
    }
    let nh = ((h as u64 * max_w as u64 + w as u64 / 2) / w as u64).max(1) as u32;
    shrink(&rgb, max_w, nh)
}

/// For each output pixel along one side: the first source pixel it covers and the share of each
/// one, in 1/65536ths summing to 65536. Every source pixel counts by the part of it inside.
fn spans(from: u32, to: u32) -> Vec<(usize, Vec<u32>)> {
    let step = from as f64 / to as f64;
    (0..to)
        .map(|i| {
            let (a, b) = (i as f64 * step, ((i + 1) as f64 * step).min(from as f64));
            let first = a.floor() as usize;
            let mut w: Vec<u32> = (first..(b.ceil() as usize).max(first + 1)).map(|s| (((s as f64 + 1.0).min(b) - (s as f64).max(a)) / step * 65536.0).round() as u32).collect();
            // rounding: the whole is exact, so a flat colour stays the same colour
            let sum: u32 = w.iter().sum();
            if let Some(m) = w.iter_mut().max() {
                *m = (*m + 65536).saturating_sub(sum);
            }
            (first, w)
        })
        .collect()
}

/// Area-average shrink, rows then columns. About as sharp as a triangle filter for text at these
/// ratios and several times cheaper, which counts at 15 frames a second.
fn shrink(src: &image::RgbImage, ow: u32, oh: u32) -> image::RgbImage {
    let (w, h) = src.dimensions();
    let (xs, ys) = (spans(w, ow), spans(h, oh));
    let s = src.as_raw();
    // rows first: h rows of ow pixels, kept in 16.16
    let mut mid = vec![0u32; (h * ow * 3) as usize];
    for y in 0..h as usize {
        let row = &s[y * w as usize * 3..(y + 1) * w as usize * 3];
        let out = &mut mid[y * ow as usize * 3..(y + 1) * ow as usize * 3];
        for (ox, (first, ws)) in xs.iter().enumerate() {
            let mut acc = [0u32; 3];
            for (k, wt) in ws.iter().enumerate() {
                let p = (first + k) * 3;
                acc[0] += row[p] as u32 * wt;
                acc[1] += row[p + 1] as u32 * wt;
                acc[2] += row[p + 2] as u32 * wt;
            }
            out[ox * 3..ox * 3 + 3].copy_from_slice(&[acc[0] >> 8, acc[1] >> 8, acc[2] >> 8]);
        }
    }
    let mut out = vec![0u8; (oh * ow * 3) as usize];
    let line = ow as usize * 3;
    for (oy, (first, ws)) in ys.iter().enumerate() {
        let dst = &mut out[oy * line..(oy + 1) * line];
        let mut acc = vec![0u64; line];
        for (k, wt) in ws.iter().enumerate() {
            let r = &mid[(first + k) * line..(first + k + 1) * line];
            for (a, v) in acc.iter_mut().zip(r) {
                *a += *v as u64 * *wt as u64;
            }
        }
        for (d, a) in dst.iter_mut().zip(&acc) {
            // 8 bits of the row pass and 16 of this one
            *d = ((a + (1 << 23)) >> 24).min(255) as u8;
        }
    }
    image::RgbImage::from_raw(ow, oh, out).expect("sizes match")
}

/// The real screen: the display with the window in front, reduced to `max_w` picture pixels.
pub struct ScreenSource {
    pub max_w: u32,
}

impl FrameSource for ScreenSource {
    fn grab(&mut self) -> Result<Grab, String> {
        let f = crate::desktop::capture_scaled(self.max_w)?;
        let rgb = fit_width(f.rgb, self.max_w);
        let map = PictureMap { pic_w: rgb.width() as f64, pic_h: rgb.height() as f64, origin: f.origin, size_pts: f.size_pts };
        Ok(Grab { rgb, map, cursor_pt: crate::desktop::cursor() })
    }
    fn part(&mut self, a: &Rect) -> Result<image::RgbImage, String> {
        crate::desktop::capture_part(a.x0, a.y0, a.width(), a.height())
    }
}

/// Learns tiles that keep changing while nothing else happens — a blinking caret,
/// a spinner, a clock — and ignores them for a while.
pub struct NoiseTracker {
    cols: u32,
    rows: u32,
    changes: Vec<[u64; 4]>,
    until_us: Vec<u64>,
    pub window_us: u64,
    pub hold_us: u64,
    pub min_changes: usize,
}

impl NoiseTracker {
    pub fn new() -> Self {
        NoiseTracker { cols: 0, rows: 0, changes: Vec::new(), until_us: Vec::new(), window_us: 3_000_000, hold_us: 4_000_000, min_changes: 3 }
    }
    pub fn update(&mut self, grid: &TileGrid, changed: &[bool], now_us: u64) {
        if self.cols != grid.cols || self.rows != grid.rows {
            self.cols = grid.cols;
            self.rows = grid.rows;
            self.changes = vec![[0; 4]; grid.len()];
            self.until_us = vec![0; grid.len()];
        }
        for (i, c) in changed.iter().enumerate() {
            if !*c {
                continue;
            }
            let ring = &mut self.changes[i];
            ring.rotate_right(1);
            ring[0] = now_us.max(1);
            let recent = ring.iter().filter(|t| **t > 0 && now_us.saturating_sub(**t) <= self.window_us).count();
            if recent >= self.min_changes {
                self.until_us[i] = now_us + self.hold_us;
            }
        }
    }
    pub fn masked(&self, i: usize, now_us: u64) -> bool {
        self.until_us.get(i).map(|u| *u > now_us).unwrap_or(false)
    }
    pub fn count(&self, now_us: u64) -> usize {
        self.until_us.iter().filter(|u| **u > now_us).count()
    }
}

impl Default for NoiseTracker {
    fn default() -> Self {
        Self::new()
    }
}

pub struct FrameHub {
    clock: Clock,
    source: Mutex<Box<dyn FrameSource>>,
    latest: Mutex<Option<Frame>>,
    cv: Condvar,
    history: Mutex<VecDeque<Arc<FrameMeta>>>,
    next_id: AtomicU64,
    pub noise: Mutex<NoiseTracker>,
    /// Set by the runner while it acts or waits on a barrier: the noise tracker
    /// only learns from frames when we are not changing the screen ourselves.
    pub acting: AtomicBool,
    threaded: AtomicBool,
    stop: AtomicBool,
    pub tile_threshold: u8,
}

impl FrameHub {
    pub fn new(source: Box<dyn FrameSource>, clock: Clock) -> Arc<Self> {
        Arc::new(FrameHub {
            clock,
            source: Mutex::new(source),
            latest: Mutex::new(None),
            cv: Condvar::new(),
            history: Mutex::new(VecDeque::new()),
            next_id: AtomicU64::new(1),
            noise: Mutex::new(NoiseTracker::new()),
            acting: AtomicBool::new(false),
            threaded: AtomicBool::new(false),
            stop: AtomicBool::new(false),
            tile_threshold: 6,
        })
    }

    pub fn clock(&self) -> Clock {
        self.clock
    }

    pub fn grab_now(&self) -> Result<Frame, String> {
        let mut src = self.source.lock().unwrap();
        let captured_us = self.clock.now_us();
        let g = src.grab()?;
        drop(src);
        let tiles = TileGrid::from_rgb(&g.rgb);
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let meta = Arc::new(FrameMeta { id, captured_us, map: g.map, cursor_pt: g.cursor_pt, tiles });
        let frame = Frame { meta: meta.clone(), rgb: Arc::new(g.rgb) };
        let mut latest = self.latest.lock().unwrap();
        if let Some(prev) = latest.as_ref() {
            if prev.meta.id > id {
                return Ok(frame); // a newer frame already won
            }
            if !prev.meta.same_display(&meta) {
                // what blinked on the other display says nothing about this one
                *self.noise.lock().unwrap() = NoiseTracker::new();
            } else if let Some(ch) = prev.meta.tiles.diff(&meta.tiles, self.tile_threshold) {
                let frac = ch.iter().filter(|c| **c).count() as f64 / ch.len().max(1) as f64;
                if !self.acting.load(Ordering::Relaxed) && frac < 0.01 {
                    self.noise.lock().unwrap().update(&meta.tiles, &ch, captured_us);
                }
            }
        }
        *latest = Some(frame.clone());
        drop(latest);
        let mut h = self.history.lock().unwrap();
        h.push_back(meta);
        while h.len() > HISTORY {
            h.pop_front();
        }
        drop(h);
        self.cv.notify_all();
        Ok(frame)
    }

    /// A part of the screen as it is now, sharper than the frames.
    pub fn part(&self, area: &Rect) -> Result<image::RgbImage, String> {
        self.source.lock().unwrap().part(area)
    }

    /// Keep grabbing in the background (`interval` between grabs).
    pub fn spawn(self: &Arc<Self>, interval: Duration) -> std::thread::JoinHandle<()> {
        self.threaded.store(true, Ordering::SeqCst);
        let hub = self.clone();
        std::thread::spawn(move || {
            while !hub.stop.load(Ordering::Relaxed) {
                let t = Instant::now();
                let _ = hub.grab_now();
                let left = interval.saturating_sub(t.elapsed());
                std::thread::sleep(left.max(Duration::from_millis(2)));
            }
        })
    }

    pub fn shutdown(&self) {
        self.stop.store(true, Ordering::SeqCst);
    }

    pub fn latest(&self) -> Option<Frame> {
        self.latest.lock().unwrap().clone()
    }

    pub fn meta(&self, id: u64) -> Option<Arc<FrameMeta>> {
        let h = self.history.lock().unwrap();
        h.iter().rev().find(|m| m.id == id).cloned()
    }

    /// Frame metadata captured in (after_us, until_us], oldest first.
    pub fn metas_between(&self, after_us: u64, until_us: u64) -> Vec<Arc<FrameMeta>> {
        let h = self.history.lock().unwrap();
        h.iter().filter(|m| m.captured_us > after_us && m.captured_us <= until_us).cloned().collect()
    }

    /// A frame captured no earlier than `after_us`.
    pub fn fresh(&self, after_us: u64, timeout: Duration) -> Result<Frame, String> {
        if !self.threaded.load(Ordering::SeqCst) {
            return self.grab_now();
        }
        let deadline = Instant::now() + timeout;
        let mut g = self.latest.lock().unwrap();
        loop {
            if let Some(f) = g.as_ref() {
                if f.meta.captured_us >= after_us {
                    return Ok(f.clone());
                }
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                drop(g);
                return self.grab_now();
            }
            g = self.cv.wait_timeout(g, left).unwrap().0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_come_to_the_planner_at_one_width() {
        let pic = |w, h| image::RgbImage::new(w, h);
        // A 1920-px display captured at full size: resized to 1024, same shape.
        assert_eq!(fit_width(pic(1920, 1080), 1024).dimensions(), (1024, 576));
        // A Retina display halved to 1440.
        assert_eq!(fit_width(pic(1440, 900), 1024).dimensions(), (1024, 640));
        // Already close enough: left alone, no extra blur.
        assert_eq!(fit_width(pic(1024, 640), 1024).dimensions(), (1024, 640));
        assert_eq!(fit_width(pic(1080, 720), 1024).dimensions(), (1080, 720));
        assert_eq!(fit_width(pic(800, 600), 1024).dimensions(), (800, 600));
    }

    #[test]
    fn shrinking_keeps_colours_and_detail() {
        // a flat colour stays exactly that colour
        let flat = image::RgbImage::from_pixel(1920, 1080, image::Rgb([200, 30, 90]));
        assert!(fit_width(flat, 1024).pixels().all(|p| p.0 == [200, 30, 90]));
        // a busy picture comes out close to a triangle filter's
        let busy = image::RgbImage::from_fn(1920, 1080, |x, y| image::Rgb([(x * 7 % 256) as u8, (y * 3 % 256) as u8, if (x / 3 + y / 5) % 2 == 0 { 255 } else { 0 }]));
        let ours = fit_width(busy.clone(), 1024);
        let theirs = image::imageops::resize(&busy, 1024, 576, image::imageops::FilterType::Triangle);
        let diff: u64 = ours.as_raw().iter().zip(theirs.as_raw()).map(|(a, b)| (*a as i64 - *b as i64).unsigned_abs()).sum();
        let mean = diff as f64 / ours.as_raw().len() as f64;
        assert!(mean < 12.0, "mean difference {:.1}", mean);
    }

    #[test]
    #[ignore = "timing on this machine; run with --ignored --nocapture"]
    fn fit_width_is_quick() {
        let src = image::RgbImage::from_fn(1920, 1080, |x, y| image::Rgb([x as u8, y as u8, (x ^ y) as u8]));
        let t = Instant::now();
        for _ in 0..20 {
            std::hint::black_box(fit_width(src.clone(), 1024));
        }
        println!("fit 1920x1080 -> 1024: {:.1} ms", t.elapsed().as_secs_f64() * 1000.0 / 20.0);
    }

    /// Two displays of one size, the same picture on both: only the place tells them apart.
    struct Two(std::cell::Cell<f64>);
    impl FrameSource for Two {
        fn grab(&mut self) -> Result<Grab, String> {
            let x = self.0.replace(-640.0);
            let map = PictureMap { pic_w: 640.0, pic_h: 400.0, origin: (x, 0.0), size_pts: (640.0, 400.0) };
            Ok(Grab { rgb: image::RgbImage::new(640, 400), map, cursor_pt: (0.0, 0.0) })
        }
    }

    #[test]
    fn another_display_is_another_picture() {
        let hub = FrameHub::new(Box::new(Two(std::cell::Cell::new(0.0))), Clock::new());
        let a = hub.grab_now().unwrap();
        {
            let mut n = hub.noise.lock().unwrap();
            (1..=4).for_each(|t| n.update(&a.meta.tiles, &vec![true; a.meta.tiles.len()], t));
            assert!(n.count(5) > 0);
        }
        let b = hub.grab_now().unwrap();
        assert!(!a.meta.same_display(&b.meta));
        assert_eq!(b.meta.map.to_points(320.0, 200.0), (-320.0, 200.0), "a click goes to the display of the picture");
        assert_eq!(hub.noise.lock().unwrap().count(5), 0, "what blinked there is not looked for here");
        assert!(b.meta.same_display(&hub.grab_now().unwrap().meta));
    }

    #[test]
    fn a_closer_look_stays_on_the_picture() {
        assert_eq!(part_of([300.0, 200.0, 100.0, 50.0], 1024.0, 640.0), Some([100.0, 50.0, 300.0, 200.0]));
        assert_eq!(part_of([900.0, -20.0, 1200.0, 100.0], 1024.0, 640.0), Some([900.0, 0.0, 1024.0, 100.0]));
        assert_eq!(part_of([2000.0, 10.0, 2200.0, 90.0], 1024.0, 640.0), None);
        assert_eq!(part_of([10.0, 10.0, 12.0, 12.0], 1024.0, 640.0), None);
        assert_eq!(part_of([f64::NAN, 0.0, 100.0, 100.0], 1024.0, 640.0), None);
        // small: drawn bigger, not more than 3 times; huge: reduced
        assert_eq!(fit_part(image::RgbImage::new(200, 100)).dimensions(), (600, 300));
        assert_eq!(fit_part(image::RgbImage::new(3072, 1000)).dimensions(), (1536, 500));
    }
}
