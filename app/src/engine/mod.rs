//! Engine v0 — the reflex layer of our three-level scheme (see ENGINE_V0.md).
//!
//! Vertical slice without models: frames with ids and monotonic time (last frame
//! wins), a DSL executor fed by a begin/delta/ready/cancelled stream, the freshness
//! rule (a command carries the frame it was decided on and is rejected as stale
//! when the screen changed near its target not because of us), a barrier after
//! UI-changing actions, `expect` checks (AX predicate, OCR text in a region),
//! failure handling (skip the rest, release all, escalate with a fresh frame,
//! session keeps going) and per-command timings.

#[cfg(test)]
mod condition_tests;

pub mod daemon;
pub mod frames;
pub mod guard;
pub mod prefs;
pub mod print;
pub mod fresh;
pub mod probes;
pub mod protocol;
pub mod runner;
pub mod speech;
pub mod selftest;
pub mod world;
#[cfg(target_os = "macos")]
pub mod background;
#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(target_os = "windows")]
pub mod windows;

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

/// One monotonic clock for frames, commands, input and results.
/// Microseconds since the session began.
#[derive(Clone, Copy, Debug)]
pub struct Clock {
    epoch: Instant,
}

impl Clock {
    pub fn new() -> Self {
        Clock { epoch: Instant::now() }
    }
    pub fn now_us(&self) -> u64 {
        self.epoch.elapsed().as_micros() as u64
    }
    /// The moment `us` microseconds after the session began.
    pub fn instant_at(&self, us: u64) -> Instant {
        self.epoch + std::time::Duration::from_micros(us)
    }
}

impl Default for Clock {
    fn default() -> Self {
        Self::new()
    }
}

/// A rectangle in global desktop points.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

impl Rect {
    pub fn new(x0: f64, y0: f64, x1: f64, y1: f64) -> Self {
        Rect { x0: x0.min(x1), y0: y0.min(y1), x1: x0.max(x1), y1: y0.max(y1) }
    }
    pub fn around(x: f64, y: f64, r: f64) -> Self {
        Rect::new(x - r, y - r, x + r, y + r)
    }
    pub fn inflate(&self, m: f64) -> Self {
        Rect::new(self.x0 - m, self.y0 - m, self.x1 + m, self.y1 + m)
    }
    pub fn intersects(&self, o: &Rect) -> bool {
        self.x0 < o.x1 && o.x0 < self.x1 && self.y0 < o.y1 && o.y0 < self.y1
    }
    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x0 && x <= self.x1 && y >= self.y0 && y <= self.y1
    }
    pub fn union(&self, o: &Rect) -> Self {
        Rect::new(self.x0.min(o.x0), self.y0.min(o.y0), self.x1.max(o.x1), self.y1.max(o.y1))
    }
    pub fn center(&self) -> (f64, f64) {
        ((self.x0 + self.x1) / 2.0, (self.y0 + self.y1) / 2.0)
    }
    pub fn width(&self) -> f64 {
        self.x1 - self.x0
    }
    pub fn height(&self) -> f64 {
        self.y1 - self.y0
    }
    pub fn rounded(&self) -> [f64; 4] {
        [self.x0.round(), self.y0.round(), self.x1.round(), self.y1.round()]
    }
}

/// The engine on the real screen: the display with the window in front at 1024 px, about 15 frames a
/// second in the background, the executor with the cursor curve, AX and Vision OCR
/// (UI Automation and Windows.Media.Ocr on Windows).
#[cfg(any(target_os = "macos", target_os = "windows"))]
pub fn real_engine(
    out_dir: Option<PathBuf>,
    dry_run: bool,
    sink: Box<dyn FnMut(&protocol::Outbound) + Send>,
) -> Result<(runner::Engine, Arc<frames::FrameHub>), String> {
    real_engine_with_stop(out_dir, dry_run, sink, Arc::new(std::sync::atomic::AtomicBool::new(false)))
}

/// The same, with the stop flag shared with the caller (the CLI's `stop`).
#[cfg(any(target_os = "macos", target_os = "windows"))]
pub fn real_engine_with_stop(
    out_dir: Option<PathBuf>,
    dry_run: bool,
    sink: Box<dyn FnMut(&protocol::Outbound) + Send>,
    stop: Arc<std::sync::atomic::AtomicBool>,
) -> Result<(runner::Engine, Arc<frames::FrameHub>), String> {
    use crate::exec::{ExecSettings, Executor};
    if !crate::desktop::permissions().screen {
        return Err("Screen Recording is not granted: the engine cannot see frames.".into());
    }
    let hub = frames::FrameHub::new(Box::new(frames::ScreenSource { max_w: 1024 }), Clock::new());
    let first = hub.grab_now()?;
    hub.spawn(std::time::Duration::from_millis(66));
    let prefs = prefs::EnginePrefs::load();
    let settings = ExecSettings { preset: prefs.speed, text_event_ms: 0.25, pause_on_user_input: prefs.pause_on_user_input, dry_run };
    let ex = Executor::new(first.meta.map, settings, stop.clone(), Instant::now());
    let mut cfg = runner::EngineConfig { out_dir, stop, require_known_app: !dry_run, ..Default::default() };
    prefs.apply(&mut cfg);
    // the tap is wanted in a dry run too: Esc stops that as well
    let watch = crate::desktop::watch::start() && !dry_run;
    #[cfg(target_os = "macos")]
    let (ax, ocr): (Box<dyn probes::AxProbe>, Box<dyn probes::OcrProbe>) = (Box::new(macos::MacAx::new()), Box::new(macos::MacOcr));
    #[cfg(target_os = "windows")]
    let (ax, ocr): (Box<dyn probes::AxProbe>, Box<dyn probes::OcrProbe>) = (Box::new(windows::WinAx::new()), Box::new(windows::WinOcr));
    let mut eng = runner::Engine::new(cfg, hub.clone(), Box::new(ex), ax, ocr, sink);
    if watch && prefs.pause_on_user_input {
        // the event tap tells the person's input from ours by the marker on our events
        eng.set_input_watch(Box::new(|since| crate::desktop::watch::foreign_since(since).map(|k| k.name())));
    }
    Ok((eng, hub))
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub fn real_engine_with_stop(
    _: Option<PathBuf>,
    _: bool,
    _: Box<dyn FnMut(&protocol::Outbound) + Send>,
    _: Arc<std::sync::atomic::AtomicBool>,
) -> Result<(runner::Engine, Arc<frames::FrameHub>), String> {
    Err("The engine works on macOS and Windows only.".into())
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub fn real_engine(
    _: Option<PathBuf>,
    _: bool,
    _: Box<dyn FnMut(&protocol::Outbound) + Send>,
) -> Result<(runner::Engine, Arc<frames::FrameHub>), String> {
    Err("The engine works on macOS and Windows only.".into())
}

/// Parse a script: JSON lines of inbound events (blank lines and # comments skipped).
pub fn parse_script(text: &str) -> Result<Vec<protocol::Inbound>, String> {
    let mut v = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        v.push(serde_json::from_str(l).map_err(|e| format!("line {}: {}", n + 1, e))?);
    }
    Ok(v)
}

/// What a click at `pt` (desktop points, physical pixels on Windows) would hit, as
/// one JSON line: `--hit X Y`, to check a point without clicking it.
pub fn hit_test(pt: (f64, f64)) -> Result<String, String> {
    // the same coordinates as the engine's (on Windows: per-monitor DPI aware)
    let _ = crate::desktop::main_bounds();
    #[cfg(target_os = "macos")]
    let mut ax: Box<dyn probes::AxProbe> = Box::new(macos::MacAx::new());
    #[cfg(target_os = "windows")]
    let mut ax: Box<dyn probes::AxProbe> = Box::new(windows::WinAx::new());
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    return Err(format!("no hit test on this system ({:?})", pt));
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    {
        let t0 = std::time::Instant::now();
        let hit = ax.element_at(pt)?;
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        Ok(match hit {
            None => serde_json::json!({"x": pt.0, "y": pt.1, "hit": null, "ms": ms}),
            Some(h) => serde_json::json!({
                "x": pt.0, "y": pt.1, "ms": ms,
                "hit": {"role": h.role, "title": h.title, "frame": h.frame, "enabled": h.enabled, "in_web": h.in_web, "app": h.bundle, "around": h.around, "id": h.id},
            }),
        }
        .to_string())
    }
}
