//! "Word flight": what was said flies out of the indicator and lands in the input field. Only the
//! calculations are here; the program draws.

/// How long one word flies.
pub const DURATION_S: f64 = 0.42;
/// The words take off one after another with this step.
pub const STAGGER_S: f64 = 0.04;
/// No more pieces than this fly: a long text is divided into this many parts.
pub const MOST_PIECES: usize = 8;
/// The share of the path after which a word counts as landed (the text is inserted then).
pub const LANDING_SHARE: f64 = 0.92;
/// How long to wait for the window to pick up the flight and the words to take off before inserting the text without it.
pub const TAKEOFF_PATIENCE_S: f64 = 0.8;
/// A margin after the last piece lands, so that the text does not appear before the words.
const SETTLE_S: f64 = 0.03;
/// The height of a field's line relative to the size of its letters: it tells what size the words will land at.
pub const LINE_PER_SIZE: f64 = 1.2;
/// How many times wider than its height the caret, or the character before it, can be.
const CARET_WIDEST: f64 = 2.0;
/// Colors by "heat": from light blue to almost white.
const STOPS: [(f64, f64, f64); 4] = [(0.36, 0.60, 0.98), (0.56, 0.74, 1.0), (0.78, 0.88, 1.0), (0.96, 0.98, 1.0)];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

/// A rectangle in Accessibility coordinates: the origin is at the top left.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    /// The same rectangle in AppKit coordinates (the origin is the lower left of the main screen).
    pub fn to_appkit(self, primary_height: f64) -> Rect {
        Rect { y: primary_height - (self.y + self.h), ..self }
    }

    /// Whether this looks like a real caret: some programs answer with zeros or with the whole field.
    pub fn plausible_caret(&self) -> bool {
        let finite = [self.x, self.y, self.w, self.h].iter().all(|v| v.is_finite());
        // A caret is a bar or one character; a rectangle much wider than its height is the whole field.
        let narrow = self.w >= 0.0 && self.w <= self.h * CARET_WIDEST;
        finite && narrow && self.h > 2.0 && self.h < 200.0 && (self.x != 0.0 || self.y != 0.0 || self.w != 0.0)
    }
}

/// When the words really took off and when they will land. The window does not start the flight at the very
/// moment it was ordered, so the insertion waits not for "so long after the command" but for the landing counted from the real takeoff.
#[derive(Debug, Default)]
pub struct Clock {
    state: std::sync::Mutex<Option<Takeoff>>,
    changed: std::sync::Condvar,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Takeoff {
    /// Took off at this moment.
    At(std::time::Instant),
    /// The window did not start the flight.
    Refused,
}

/// When the last of `pieces` pieces lands, counted from the takeoff of the first (seconds).
pub fn last_landing(pieces: usize) -> f64 {
    pieces.saturating_sub(1) as f64 * STAGGER_S + DURATION_S * LANDING_SHARE
}

impl Clock {
    fn set(&self, takeoff: Takeoff) {
        let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
        state.get_or_insert(takeoff);
        self.changed.notify_all();
    }

    /// The words took off at the moment `at`.
    pub fn started(&self, at: std::time::Instant) {
        self.set(Takeoff::At(at));
    }

    /// There will be no flight.
    pub fn refused(&self) {
        self.set(Takeoff::Refused);
    }

    /// Waits for the takeoff, but no longer than `patience`, and then for the landing of the last of `pieces` pieces.
    /// `true`: the words flew and landed; `false`: there is no flight or it was stopped (`stop`), and the text can go in at once.
    pub fn wait_for_landing(&self, pieces: usize, patience: std::time::Duration, stop: &dyn Fn() -> bool) -> bool {
        use std::time::{Duration, Instant};
        let step = Duration::from_millis(10);
        let give_up = Instant::now() + patience;
        let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
        let takeoff = loop {
            match *state {
                Some(Takeoff::Refused) => return false,
                Some(Takeoff::At(at)) => break at,
                None => {}
            }
            if stop() || Instant::now() >= give_up {
                return false;
            }
            state = self.changed.wait_timeout(state, step).unwrap_or_else(|p| p.into_inner()).0;
        };
        drop(state);
        let lands = takeoff + Duration::from_secs_f64(last_landing(pieces) + SETTLE_S);
        while Instant::now() < lands {
            if stop() {
                return false;
            }
            std::thread::sleep(step.min(lands.saturating_duration_since(Instant::now())));
        }
        true
    }
}

/// The loudness of the recording (dB of full scale) as a flight strength of 0.12…0.92.
pub fn intensity(dbfs: f32) -> f64 {
    ((dbfs as f64 + 50.0) / 35.0).clamp(0.0, 1.0) * 0.8 + 0.12
}

fn smooth(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The pieces of the text for the flight: words, or neighbors together if there are many.
pub fn pieces(text: &str) -> Vec<String> {
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.len() <= MOST_PIECES {
        return words.iter().map(|w| w.to_string()).collect();
    }
    (0..MOST_PIECES)
        .map(|i| words[i * words.len() / MOST_PIECES..(i + 1) * words.len() / MOST_PIECES].join(" "))
        .collect()
}

/// The arc of one piece.
#[derive(Clone, Copy, Debug)]
pub struct Path {
    pub from: Point,
    pub to: Point,
    pub intensity: f64,
    bend: f64,
    pub duration: f64,
    /// How far the word overshoots the target before it comes back.
    back: f64,
}

impl Path {
    pub fn new(from: Point, to: Point, intensity: f64, index: usize) -> Path {
        let intensity = intensity.clamp(0.0, 1.0);
        let distance = (to.x - from.x).hypot(to.y - from.y);
        let duration = DURATION_S;
        // Neighboring words bend to different sides, each a little in its own way.
        let side = if index.is_multiple_of(2) { -1.0 } else { 1.0 };
        let noise = ((index as f64 * 78.233 + 1.7).sin() * 43758.545).fract().abs();
        let bend = side * (intensity * 0.14 + 0.1) * (noise * 0.45 + 0.55);
        let back = ((intensity * 1.6 + 1.6) * 22.0 / (4.0 * distance.max(60.0))).cbrt();
        Path { from, to, intensity, bend, duration, back }
    }

    pub fn point(&self, time: f64) -> Point {
        let u = 1.0 - (time / self.duration).clamp(0.0, 1.0);
        // An ease-out with overshoot.
        let e = 1.0 - (self.back + 1.0) * u * u * u + self.back * u * u;
        let (dx, dy) = (self.to.x - self.from.x, self.to.y - self.from.y);
        let control = Point { x: (self.from.x + self.to.x) / 2.0 - dy * self.bend, y: (self.from.y + self.to.y) / 2.0 + dx * self.bend };
        let rest = 1.0 - e;
        Point {
            x: rest * rest * self.from.x + 2.0 * rest * e * control.x + e * e * self.to.x,
            y: rest * rest * self.from.y + 2.0 * rest * e * control.y + e * e * self.to.y,
        }
    }

    /// The tilt along the direction of flight; it straightens towards the end of the path.
    pub fn angle(&self, time: f64) -> f64 {
        let step = 1.0 / 120.0;
        let (a, b) = (self.point((time - step).max(0.0)), self.point(time.max(step)));
        let mut angle = (b.y - a.y).atan2(b.x - a.x);
        let half = std::f64::consts::FRAC_PI_2;
        if angle > half {
            angle -= std::f64::consts::PI;
        }
        if angle < -half {
            angle += std::f64::consts::PI;
        }
        angle * 0.22 * (1.0 - smooth((time / self.duration - 0.15) / 0.7))
    }

    /// The "heat" in flight: the color is chosen by it.
    pub fn heat(&self, time: f64) -> f64 {
        let start = self.intensity * 0.82 + 0.08;
        let hot = start.max(0.75);
        start + (hot - start) * smooth((time / self.duration - 0.15) / 0.7)
    }

    /// How long the glow fades after landing.
    pub fn cooling(&self) -> f64 {
        self.intensity * 0.18 + 0.24
    }

    pub fn landing(&self) -> f64 {
        self.duration * LANDING_SHARE
    }
}

pub fn tone(heat: f64) -> (f64, f64, f64) {
    let at = heat.clamp(0.0, 1.0) * 3.0;
    let low = (at as usize).min(2);
    let part = at - low as f64;
    let mix = |a: f64, b: f64| a + (b - a) * part;
    let (a, b) = (STOPS[low], STOPS[low + 1]);
    (mix(a.0, b.0), mix(a.1, b.1), mix(a.2, b.2))
}

/// Where one can land: the bounds of the field in AppKit coordinates (y axis up).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    /// Where a wrapped line starts and where a line ends.
    pub left: f64,
    pub right: f64,
    /// The lower and upper edges of the field, if they are known.
    pub bottom: Option<f64>,
    pub top: Option<f64>,
    /// A one-line field: its text does not wrap but moves left, keeping the caret at the right edge.
    pub single_line: bool,
}

impl Bounds {
    /// The bounds from the field (Accessibility coordinates), the caret and the edge of the screen. A field that is missing or
    /// does not contain the caret limits nothing; only the right edge of the screen does.
    pub fn of(field: Option<Rect>, caret: Rect, screen_right: f64, primary_height: f64) -> Bounds {
        match field {
            Some(field) if field.w > 40.0 && caret_in(field, caret, primary_height) => {
                let f = field.to_appkit(primary_height);
                Bounds { left: f.x + 6.0, right: f.x + f.w - 6.0, bottom: Some(f.y), top: Some(f.y + f.h), single_line: f.h < caret.h * SINGLE_LINE_BELOW }
            }
            _ => Bounds { left: caret.x, right: screen_right, bottom: None, top: None, single_line: false },
        }
    }
}

/// A field lower than this many caret heights counts as one-line.
const SINGLE_LINE_BELOW: f64 = 1.7;

/// Whether the caret (already in AppKit coordinates) lies in the field (still in Accessibility ones).
fn caret_in(field: Rect, caret: Rect, primary_height: f64) -> bool {
    let f = field.to_appkit(primary_height);
    caret.x >= f.x && caret.x <= f.x + f.w && caret.y + caret.h / 2.0 >= f.y - 2.0 && caret.y + caret.h / 2.0 <= f.y + f.h + 2.0
}

/// Where the pieces land: rightwards from the caret, wrapping to the next line, and in a one-line field where the
/// text will really end up, at the right edge. Returns the centers of the pieces in AppKit coordinates (y axis up);
/// `caret` is in them too. `widths` are the widths of the pieces in the letters they will have in the field.
pub fn landings(widths: &[f64], caret: Rect, space: f64, bounds: Bounds) -> Vec<Point> {
    let first = caret.x + caret.w;
    let y0 = caret.y + caret.h / 2.0;
    if bounds.single_line {
        let total = widths.iter().sum::<f64>() + space * widths.len().saturating_sub(1) as f64;
        // It does not fit: the text scrolls, and its end stays at the right edge.
        let start = if first + total > bounds.right { bounds.right - total } else { first };
        let mut x = start;
        return widths
            .iter()
            .map(|width| {
                // The beginning that did not fit has gone past the field's left edge: such pieces land at the edge and fade.
                let centre = Point { x: (x + width / 2.0).max(bounds.left + width / 2.0), y: y0 };
                x += width + space;
                centre
            })
            .collect();
    }
    let (mut x, mut y) = (first, y0);
    let mut spots: Vec<Point> = widths
        .iter()
        .map(|width| {
            if x + width > bounds.right + 0.5 && x > bounds.left + 0.5 {
                x = bounds.left;
                y -= caret.h;
            }
            let centre = Point { x: x + width / 2.0, y };
            x += width + space;
            centre
        })
        .collect();
    // Added lines do not go below the field: it scrolls, and the whole insertion shifts up.
    if let (Some(bottom), Some(last)) = (bounds.bottom, spots.last().map(|p| p.y)) {
        let floor = bottom + caret.h / 2.0;
        if last < floor {
            let up = floor - last;
            let ceiling = bounds.top.map_or(f64::MAX, |top| top - caret.h / 2.0);
            spots.iter_mut().for_each(|p| p.y = (p.y + up).min(ceiling));
        }
    }
    spots
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_text_flies_in_eight_pieces_and_keeps_every_word() {
        let text = "one two three four five six seven eight nine ten eleven";
        let parts = pieces(text);
        assert_eq!(parts.len(), MOST_PIECES);
        assert_eq!(parts.join(" "), text);
    }

    #[test]
    fn a_whole_field_is_not_a_caret() {
        let rect = |w, h| Rect { x: 100.0, y: 200.0, w, h };
        assert!(rect(0.0, 18.0).plausible_caret());
        assert!(rect(14.0, 18.0).plausible_caret());
        assert!(!rect(600.0, 24.0).plausible_caret());
        assert!(!rect(-1.0, 18.0).plausible_caret());
    }

    #[test]
    fn path_starts_at_the_indicator_and_ends_at_the_caret() {
        let path = Path::new(Point { x: 0.0, y: 0.0 }, Point { x: 600.0, y: 300.0 }, 0.5, 1);
        let start = path.point(0.0);
        assert!((start.x - path.from.x).abs() < 1e-6 && (start.y - path.from.y).abs() < 1e-6);
        let end = path.point(path.duration);
        assert!((end.x - 600.0).abs() < 1e-6 && (end.y - 300.0).abs() < 1e-6);
        assert!(path.angle(path.duration).abs() < 1e-9);
    }

    fn caret() -> Rect {
        Rect { x: 400.0, y: 300.0, w: 1.0, h: 20.0 }
    }

    fn open_field() -> Bounds {
        Bounds { left: 300.0, right: 800.0, bottom: Some(200.0), top: Some(500.0), single_line: false }
    }

    #[test]
    fn words_start_right_after_the_caret_and_wrap_to_the_line_below() {
        let spots = landings(&[100.0, 100.0, 300.0], caret(), 4.0, open_field());
        assert!((spots[0].x - 451.0).abs() < 1e-9 && (spots[0].y - 310.0).abs() < 1e-9);
        assert!((spots[1].x - 555.0).abs() < 1e-9 && spots[1].y == spots[0].y);
        // The third does not fit before 800: it is on the next line, from the left edge of the field.
        assert!((spots[2].x - 450.0).abs() < 1e-9 && (spots[2].y - 290.0).abs() < 1e-9);
    }

    #[test]
    fn a_piece_wider_than_the_line_still_lands_on_its_own_line() {
        let spots = landings(&[900.0], Rect { x: 700.0, ..caret() }, 4.0, open_field());
        assert_eq!(spots.len(), 1);
        assert!(spots[0].y < 310.0);
    }

    #[test]
    fn a_single_line_field_never_gets_a_second_line() {
        let bounds = Bounds { left: 300.0, right: 800.0, bottom: Some(296.0), top: Some(328.0), single_line: true };
        let spots = landings(&[100.0, 100.0, 100.0], caret(), 4.0, bounds);
        assert!(spots.iter().all(|p| p.y == 310.0));
        assert!((spots[0].x - 451.0).abs() < 1e-9);
    }

    #[test]
    fn a_single_line_field_scrolls_so_the_end_stays_at_the_right_edge() {
        let bounds = Bounds { left: 300.0, right: 800.0, bottom: Some(296.0), top: Some(328.0), single_line: true };
        let spots = landings(&[200.0, 200.0, 200.0], caret(), 4.0, bounds);
        let last = spots.last().unwrap();
        assert!((last.x + 100.0 - 800.0).abs() < 1e-9, "the end is at the right edge: {last:?}");
        assert!(spots.iter().all(|p| p.x >= 300.0));
    }

    #[test]
    fn lines_do_not_go_below_the_bottom_of_the_field() {
        // The caret is at the very bottom: the second and third lines would go below the field, so the insertion shifts up.
        let bounds = Bounds { bottom: Some(285.0), top: Some(500.0), ..open_field() };
        let spots = landings(&[400.0, 400.0, 400.0], caret(), 4.0, bounds);
        assert!(spots.iter().all(|p| p.y >= 285.0 + 10.0 - 1e-9), "{spots:?}");
        assert!(spots.windows(2).all(|w| w[1].y <= w[0].y));
    }

    #[test]
    fn field_bounds_are_read_from_the_field_the_caret_is_in() {
        // The field in Accessibility coordinates (y down), the screen is 1000 high: the field takes y 600…700, which is 300…400 from the bottom.
        let field = Rect { x: 300.0, y: 600.0, w: 500.0, h: 100.0 };
        let inside = Rect { x: 400.0, y: 350.0, w: 1.0, h: 20.0 };
        let bounds = Bounds::of(Some(field), inside, 1900.0, 1000.0);
        assert_eq!((bounds.left, bounds.right), (306.0, 794.0));
        assert!(!bounds.single_line);
        // The caret is outside the field: the field is not taken into account.
        let outside = Rect { x: 1200.0, ..inside };
        let free = Bounds::of(Some(field), outside, 1900.0, 1000.0);
        assert_eq!((free.left, free.right, free.bottom), (1200.0, 1900.0, None));
        // A low field is a one-line field.
        let thin = Rect { y: 640.0, h: 28.0, ..field };
        assert!(Bounds::of(Some(thin), inside, 1900.0, 1000.0).single_line);
    }

    #[test]
    fn the_clock_waits_for_the_last_landing_from_the_real_takeoff() {
        use std::time::{Duration, Instant};
        let clock = Clock::default();
        clock.started(Instant::now() - Duration::from_millis(100));
        let begun = Instant::now();
        assert!(clock.wait_for_landing(1, Duration::from_secs(1), &|| false));
        let waited = begun.elapsed().as_secs_f64();
        // Took off 0.1 s ago: what is left to wait is the landing minus that 0.1 s.
        assert!(waited > last_landing(1) + SETTLE_S - 0.1 - 0.01 && waited < last_landing(1) + 0.2, "{waited}");
    }

    #[test]
    fn the_clock_does_not_hold_the_paste_when_the_window_never_takes_off() {
        use std::time::{Duration, Instant};
        let clock = Clock::default();
        let begun = Instant::now();
        assert!(!clock.wait_for_landing(8, Duration::from_millis(120), &|| false));
        assert!(begun.elapsed() < Duration::from_millis(400));
        let refused = Clock::default();
        refused.refused();
        let begun = Instant::now();
        assert!(!refused.wait_for_landing(8, Duration::from_secs(1), &|| false));
        assert!(begun.elapsed() < Duration::from_millis(50));
    }

    #[test]
    fn a_cancelled_dictation_stops_waiting_for_the_words() {
        use std::time::{Duration, Instant};
        let clock = Clock::default();
        clock.started(Instant::now());
        let begun = Instant::now();
        assert!(!clock.wait_for_landing(8, Duration::from_secs(1), &|| true));
        assert!(begun.elapsed() < Duration::from_millis(100));
    }

    #[test]
    fn the_last_piece_lands_later_the_more_pieces_there_are() {
        assert!(last_landing(8) > last_landing(1));
        assert!((last_landing(1) - DURATION_S * LANDING_SHARE).abs() < 1e-12);
    }
}
