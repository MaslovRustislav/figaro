//! The freshness rule. A command carries the frame it was decided on; before it
//! runs, that frame is compared with a fresh one. Changes are dropped when they
//! are explained: the cursor, a learned noisy tile (caret, spinner), the menu bar,
//! a declared zone, or our own action inside its attribution window. What is left
//! near the command's target makes it stale.

use super::frames::{FrameMeta, NoiseTracker};
use super::Rect;
use serde::Serialize;

#[derive(Clone, Debug)]
pub struct FreshConfig {
    /// Tile brightness difference that counts as a change (0..255).
    pub tile_threshold: u8,
    /// Neighbourhood around an explicit target rectangle, points.
    pub target_margin_pt: f64,
    /// Neighbourhood around a click or move point without a rectangle, points.
    pub point_radius_pt: f64,
    /// More than this share of the display changed (not by us) is stale anywhere.
    pub global_fraction: f64,
    /// Region around our pointer actions that is ours to change, points.
    pub own_radius_pt: f64,
    /// How long after our action its changes are attributed to us.
    pub attribution_ms: u64,
    /// Cursor mask radius, points.
    pub cursor_radius_pt: f64,
    /// Menu bar height on a display, points (clock, status icons).
    pub menu_bar_pt: f64,
}

impl Default for FreshConfig {
    fn default() -> Self {
        FreshConfig {
            tile_threshold: 6,
            target_margin_pt: 48.0,
            point_radius_pt: 64.0,
            global_fraction: 0.20,
            own_radius_pt: 96.0,
            attribution_ms: 1500,
            cursor_radius_pt: 28.0,
            menu_bar_pt: 25.0,
        }
    }
}

/// A change we caused: valid for changes seen between `from_us` and `until_us`.
#[derive(Clone, Debug, Serialize)]
pub struct OwnRegion {
    pub rect: Rect,
    pub from_us: u64,
    pub until_us: u64,
    pub step: u64,
    pub what: String,
    /// Produced by a barrier action: a command decided before it may not rely on
    /// what was there.
    pub barrier: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct Zone {
    pub rect: Rect,
    pub label: String,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct MaskStats {
    pub cursor: usize,
    pub caret_noise: usize,
    pub menu_bar: usize,
    pub zones: usize,
    pub own: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct StaleHit {
    /// `screen_changed`, `screen_changed_global`, `barrier_changed_target`,
    /// `display_changed`, `user_input`, `frame_unknown`.
    pub reason: String,
    /// For `user_input`: pointer, click or keyboard (from the event tap).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    /// Bounding box of the offending change, desktop points.
    pub region: Rect,
    /// The same box in the decision frame's picture pixels.
    pub region_px: [f64; 4],
    pub tiles: usize,
    pub changed_total: usize,
    pub masked: MaskStats,
    pub target: Option<Rect>,
    pub decision_frame: u64,
    pub current_frame: u64,
    pub age_ms: f64,
}

#[derive(Debug)]
pub enum Verdict {
    Fresh { changed: usize, significant: usize, masked: MaskStats },
    Stale(StaleHit),
}

pub struct Check<'a> {
    pub decision: &'a FrameMeta,
    pub current: &'a FrameMeta,
    /// Frames captured after the decision frame up to the current one, oldest
    /// first: they date each change, so it is ours only if it appeared while one
    /// of our actions' attribution windows was open.
    pub history: &'a [std::sync::Arc<FrameMeta>],
    pub target: Option<Rect>,
    pub own: &'a [OwnRegion],
    pub zones: &'a [Zone],
    pub noise: &'a NoiseTracker,
}

pub fn check(c: &Check, cfg: &FreshConfig) -> Verdict {
    let dec = c.decision;
    let cur = c.current;
    let age_ms = cur.captured_us.saturating_sub(dec.captured_us) as f64 / 1000.0;
    if dec.id == cur.id {
        return Verdict::Fresh { changed: 0, significant: 0, masked: MaskStats::default() };
    }
    if !dec.same_display(cur) {
        let r = cur.display_rect();
        return Verdict::Stale(StaleHit {
            scope: None,
            reason: "display_changed".into(),
            region: r,
            region_px: dec.points_to_px(&r),
            tiles: cur.tiles.len(),
            changed_total: cur.tiles.len(),
            masked: MaskStats::default(),
            target: c.target,
            decision_frame: dec.id,
            current_frame: cur.id,
            age_ms,
        });
    }
    let changed = match dec.tiles.diff(&cur.tiles, cfg.tile_threshold) {
        Some(v) => v,
        None => return Verdict::Fresh { changed: 0, significant: 0, masked: MaskStats::default() },
    };
    let menu = {
        let d = cur.display_rect();
        if d.y0.abs() < 0.5 && d.x0.abs() < 0.5 {
            Some(Rect::new(d.x0, d.y0, d.x1, d.y0 + cfg.menu_bar_pt))
        } else {
            None
        }
    };
    let near = c.target.map(|t| t.inflate(cfg.target_margin_pt));
    let mut masked = MaskStats::default();
    let mut total = 0usize;
    let mut significant = 0usize;
    let mut near_box: Option<Rect> = None;
    let mut near_tiles = 0usize;
    let mut near_external = false;
    let mut sig_box: Option<Rect> = None;
    for (i, ch) in changed.iter().enumerate() {
        if !*ch {
            continue;
        }
        total += 1;
        let r = cur.tile_rect(i);
        let (cx, cy) = r.center();
        if menu.map(|m| m.contains(cx, cy)).unwrap_or(false) {
            masked.menu_bar += 1;
            continue;
        }
        let dist = |p: (f64, f64)| ((cx - p.0).powi(2) + (cy - p.1).powi(2)).sqrt();
        if dist(dec.cursor_pt) <= cfg.cursor_radius_pt || dist(cur.cursor_pt) <= cfg.cursor_radius_pt {
            masked.cursor += 1;
            continue;
        }
        if c.noise.masked(i, cur.captured_us) {
            masked.caret_noise += 1;
            continue;
        }
        if c.zones.iter().any(|z| z.rect.intersects(&r)) {
            masked.zones += 1;
            continue;
        }
        let is_near = near.map(|n| n.intersects(&r)).unwrap_or(false);
        let changed_at = c
            .history
            .iter()
            .filter(|m| m.same_display(dec))
            .find(|m| dec.tiles.tile_differs(&m.tiles, i, cfg.tile_threshold))
            .map(|m| m.captured_us)
            .unwrap_or(cur.captured_us);
        let own = c
            .own
            .iter()
            .filter(|o| o.rect.intersects(&r) && o.from_us <= changed_at && changed_at <= o.until_us)
            .collect::<Vec<_>>();
        if !own.is_empty() {
            // Our barrier action changed the very place this command aims at
            // after the command was decided: what it saw is gone.
            let barrier_hit = is_near && own.iter().any(|o| o.barrier && o.from_us >= dec.captured_us);
            if !barrier_hit {
                masked.own += 1;
                continue;
            }
            near_tiles += 1;
            near_box = Some(near_box.map(|b| b.union(&r)).unwrap_or(r));
            continue;
        }
        significant += 1;
        sig_box = Some(sig_box.map(|b| b.union(&r)).unwrap_or(r));
        if is_near {
            near_tiles += 1;
            near_external = true;
            near_box = Some(near_box.map(|b| b.union(&r)).unwrap_or(r));
        }
    }
    let hit = |reason: &str, region: Rect, tiles: usize, masked: MaskStats| {
        Verdict::Stale(StaleHit {
            scope: None,
            reason: reason.into(),
            region,
            region_px: dec.points_to_px(&region),
            tiles,
            changed_total: total,
            masked,
            target: c.target,
            decision_frame: dec.id,
            current_frame: cur.id,
            age_ms,
        })
    };
    if near_tiles > 0 {
        let reason = if near_external { "screen_changed" } else { "barrier_changed_target" };
        return hit(reason, near_box.unwrap(), near_tiles, masked);
    }
    if significant as f64 / changed.len().max(1) as f64 > cfg.global_fraction {
        return hit("screen_changed_global", sig_box.unwrap(), significant, masked);
    }
    Verdict::Fresh { changed: total, significant, masked }
}
