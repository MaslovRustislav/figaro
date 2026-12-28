//! What Figaro's face at hand is on every system: its forms, its place, and how spoken words
//! join a command being typed. The windows are in `pet` (macOS) and `pet_win` (Windows).
//! Lengths are in points; the second axis may run either way, as the system has it.

use super::dots::Dots;
use crate::tr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// How tall the plate is, and the face inside it.
pub const SIZE: f64 = 52.0;
pub const SMALL: f64 = 36.0;
pub const INSET: f64 = (SIZE - SMALL) / 2.0;
/// The unfolded line, and the most its text may take in height.
pub const WIDE: f64 = 440.0;
pub const TALL: f64 = 168.0;
/// Round the plate: room for the cross on its corner and for the waves round the face.
pub const MARGIN: f64 = super::figure::PAD + 2.0;
pub const ROUND: f64 = 22.0;
pub const KNOB: f64 = 32.0;
pub const CROSS: f64 = 20.0;
/// How loud it is, in bars: the room they take.
pub const BARS: (f64, f64) = (26.0, 20.0);
/// The most the words of the pill may take in width.
pub const WORDS: f64 = 230.0;
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub const READ_WIDE: f64 = 364.0;
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub const READ_TALL: f64 = 323.0;
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
const READ: Duration = Duration::from_secs(4);
/// It comes no nearer to the edges of the screen.
pub const EDGE: f64 = 16.0;
/// With the pointer still for this long it goes out of sight: a film, a talk.
pub const AWAY: Duration = Duration::from_secs(30);
/// How long the pill says what was heard or what is being done.
pub const TOLD: Duration = Duration::from_millis(2500);

/// The line is unfolded.
pub static OPEN: AtomicBool = AtomicBool::new(false);
/// The face is on the screen: it alone shows the voice, whatever the recording was begun with.
pub static HERE: AtomicBool = AtomicBool::new(false);
/// It is called to the screen though it does not live there: until it is folded up.
pub static GUEST: AtomicBool = AtomicBool::new(false);
/// The voice is being taken or recognized now, or its words are being told.
pub static VOICE: AtomicBool = AtomicBool::new(false);
/// The voice is being taken now: the key is held. Not while it is recognized or told.
pub static RECORDING: AtomicBool = AtomicBool::new(false);

/// The agent's work, as the ear follows it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Work {
    /// The agent is in control.
    pub busy: bool,
    /// The agent's cursor is out: the plate is out of its way.
    pub out: bool,
    /// It waits for the person's answer.
    pub asks: bool,
    /// Where the cursor is, desktop points from the top left; None: with the system pointer.
    pub at: Option<(f64, f64)>,
    /// How it has just ended: trouble (true) or not, and in words.
    pub end: Option<(bool, String)>,
    /// It ended well.
    pub done: bool,
    /// It works, or has just worked, without the mouse and the keys; on files (true) or not.
    pub does: Option<bool>,
}

pub static WORK: Mutex<Work> = Mutex::new(Work { busy: false, out: false, asks: false, at: None, end: None, done: false, does: None });

pub fn work() -> Work {
    WORK.lock().unwrap().clone()
}

/// What the face looks like: what is heard comes first, then the work, then its end.
pub fn look(heard: Dots, voice: bool, bad: bool, work: &Work) -> Dots {
    match &work.end {
        _ if bad => Dots::Problem,
        _ if heard == Dots::Listening => heard,
        _ if voice => Dots::Thinking,
        _ if work.asks => Dots::Question,
        // the same on its way into the cursor: from violet to orange it would pass through red
        _ if work.busy => Dots::Thinking,
        Some((true, _)) => Dots::Problem,
        Some(_) if work.done => Dots::Done,
        Some(_) => Dots::Ready,
        None => heard,
    }
}

/// How long it takes to go out of sight and to come back. The agent never waits for it.
const FLIGHT: f64 = 0.25;

/// `gone` is 0 on the screen and 1 out of sight.
pub fn fly(gone: f64, out: bool, dt: f64, calm: bool) -> f64 {
    let to = if out { 1.0 } else { 0.0 };
    if calm { to } else if out { (gone + dt / FLIGHT).min(1.0) } else { (gone - dt / FLIGHT).max(0.0) }
}

/// On its way into the icon in the menu bar: where it is, what part of its size it has and how
/// solid it is.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn on_the_way(home: (f64, f64), door: (f64, f64), gone: f64) -> ((f64, f64), f64, f64) {
    let k = gone * gone * (3.0 - 2.0 * gone);
    ((home.0 + (door.0 - home.0) * k, home.1 + (door.1 - home.1) * k), 1.0 - 0.6 * k, ((1.0 - gone) / 0.3).min(1.0))
}

/// Where it lives when it is not on the screen: in the panel under the icon of the program,
/// or in the icon itself.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Den {
    /// The icon on the screen; nothing is known of it yet when it has no width.
    pub icon: (f64, f64, f64, f64),
    /// The middle of the face on the panel while that is open.
    pub panel: Option<(f64, f64)>,
    /// The face is held over the icon: let go now, it hides there.
    pub over: bool,
    /// How much of it is inside, 0..1.
    pub inside: f64,
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
static DEN: Mutex<Den> = Mutex::new(Den { icon: (0.0, 0.0, 0.0, 0.0), panel: None, over: false, inside: 1.0 });

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn den() -> Den {
    *DEN.lock().unwrap()
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn set_den(f: impl FnOnce(&mut Den)) {
    f(&mut DEN.lock().unwrap());
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
impl Den {
    /// Its door: where the face flies in and out.
    pub fn door(&self) -> Option<(f64, f64)> {
        let (x, y, w, h) = self.icon;
        self.panel.or((w > 0.0).then_some((x + w / 2.0, y + h / 2.0)))
    }

    /// Whether a face held by the pointer at `p` would go into the icon.
    pub fn takes(&self, p: (f64, f64)) -> bool {
        const NEAR: f64 = 10.0;
        let (x, y, w, h) = self.icon;
        w > 0.0 && (x - NEAR..=x + w + NEAR).contains(&p.0) && (y - NEAR..=y + h + NEAR).contains(&p.1)
    }
}

/// How it is called from the panel.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
#[derive(Clone, Debug, PartialEq)]
pub enum Call {
    /// To type to, with what is typed already.
    Line(String),
    /// Pulled out with the mouse, which still holds it: it stays where it is let go.
    Held,
}

static CALL: Mutex<Option<Call>> = Mutex::new(None);

pub fn call(c: Call) {
    let mut now = CALL.lock().unwrap();
    // keys pressed before the line is there follow each other
    *now = Some(match (now.take(), c) {
        (Some(Call::Line(a)), Call::Line(b)) => Call::Line(a + &b),
        (_, c) => c,
    });
}

/// Somebody calls it, and it has not yet heard.
pub fn calling() -> bool {
    CALL.lock().unwrap().is_some()
}

pub fn called() -> Option<Call> {
    CALL.lock().unwrap().take()
}

/// Where a face let go at `at` comes to rest: thrown, it flies on a little. Slow hands put it
/// exactly where they want it.
pub fn thrown(at: (f64, f64), speed: (f64, f64)) -> (f64, f64) {
    let fast = speed.0.hypot(speed.1);
    if fast < 400.0 { at } else { (at.0 + speed.0 * 0.12, at.1 + speed.1 * 0.12) }
}

/// Something is typed already: what is said joins it instead of being carried out.
pub static DRAFT: AtomicBool = AtomicBool::new(false);
static SAID: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Takes `text` into the line if a command is being written there now. Called by the ear.
pub fn takes(text: &str) -> bool {
    let takes = OPEN.load(Ordering::Relaxed) && DRAFT.load(Ordering::Relaxed);
    if takes {
        SAID.lock().unwrap().push(text.trim().to_string());
    }
    takes
}

/// What was said since the last question, to be put at the end of `draft`.
pub fn said(draft: &str) -> Option<String> {
    let mut out = String::new();
    for s in SAID.lock().unwrap().drain(..) {
        let before = if out.is_empty() { draft } else { &out };
        if !before.ends_with(char::is_whitespace) {
            out.push(' ');
        }
        out.push_str(&s);
    }
    (!out.is_empty()).then_some(out)
}

/// A recording begun with the button of the face, until all is recognized: it needs a button
/// to end it, and the key held does not.
#[derive(Default)]
pub struct Turn {
    pressed: Option<Instant>,
    begun: bool,
}

impl Turn {
    pub fn press(&mut self) {
        (self.pressed, self.begun) = (Some(Instant::now()), false);
    }

    /// The button was pressed and the recording is not over.
    pub fn pending(&self) -> bool {
        self.pressed.is_some()
    }

    /// Asked at every frame.
    pub fn by_button(&mut self, voice: bool) -> bool {
        // a microphone that did not start must not leave its button to the next word
        let late = self.pressed.is_some_and(|t| t.elapsed() > Duration::from_secs(3));
        if !voice && (self.begun || late) {
            (self.pressed, self.begun) = (None, false);
        }
        self.begun |= voice && self.pressed.is_some();
        self.pressed.is_some()
    }
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
#[derive(Default)]
pub struct Reading {
    text: Option<String>,
    whole: bool,
    left: Option<Instant>,
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
impl Reading {
    pub fn click(&mut self) -> bool {
        if self.text.is_none() {
            return false;
        }
        if self.whole {
            *self = Reading::default();
        } else {
            (self.whole, self.left) = (true, None);
        }
        true
    }

    pub fn whole(&self) -> bool {
        self.whole
    }

    pub fn holds(&self) -> bool {
        self.text.is_some()
    }

    pub fn says(&mut self, now: Option<&str>, cut: impl Fn(&str) -> bool, over: bool, elsewhere: bool) -> Option<String> {
        if elsewhere {
            *self = Reading::default();
            return now.map(String::from);
        }
        if over {
            self.left = None;
        }
        if self.whole {
            if over || self.left.get_or_insert_with(Instant::now).elapsed() < READ {
                return self.text.clone();
            }
            *self = Reading::default();
        }
        match now {
            Some(t) => self.text = cut(t).then(|| t.to_string()),
            None if over => {}
            None => self.text = None,
        }
        now.map(String::from).or_else(|| self.text.clone())
    }
}

/// What the person wants, after a click or a key.
#[derive(Debug, PartialEq)]
pub enum Wish {
    Say(String),
    /// Start or end a recording.
    Mic(bool),
    /// Forget what the key has begun to record: it was a part of the keys that call the line.
    Forget,
}

/// A part of the screen: its corner with the least coordinates, its width and height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// The second axis runs up on macOS and down on Windows.
const UP: bool = cfg!(target_os = "macos");
/// This near to a place it sticks to it.
const PULL: f64 = 40.0;

/// A place it can be sent to from the settings, and that it sticks to when dragged near.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Spot {
    /// In the middle above: under the camera of a Mac that has one there.
    Top,
    TopRight,
    Right,
    BottomRight,
    BottomLeft,
    Left,
    TopLeft,
}

impl Spot {
    pub const ALL: [Spot; 7] = [Spot::Top, Spot::TopRight, Spot::Right, Spot::BottomRight, Spot::BottomLeft, Spot::Left, Spot::TopLeft];

    pub fn title(self) -> &'static str {
        match self {
            Spot::Top => tr!("Above, in the middle"),
            Spot::TopRight => tr!("Upper right corner"),
            Spot::Right => tr!("At the right edge"),
            Spot::BottomRight => tr!("Lower right corner"),
            Spot::BottomLeft => tr!("Lower left corner"),
            Spot::Left => tr!("At the left edge"),
            Spot::TopLeft => tr!("Upper left corner"),
        }
    }

    /// Across from the left and down from the top, as parts of the screen.
    fn part(self) -> (f64, f64) {
        match self {
            Spot::Top => (0.5, 0.0),
            Spot::TopRight => (1.0, 0.0),
            Spot::Right => (1.0, 0.5),
            Spot::BottomRight => (1.0, 1.0),
            Spot::BottomLeft => (0.0, 1.0),
            Spot::Left => (0.0, 0.5),
            Spot::TopLeft => (0.0, 0.0),
        }
    }
}

/// Where it lives: a place with a name, or where it was dragged to, as parts of the
/// screen's width and height.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(untagged)]
pub enum Home {
    Spot(Spot),
    At(f64, f64),
}

impl Default for Home {
    /// On Windows the upper corner is the place of a full-screen window's close button, and
    /// the icon by the clock is near the lower one.
    fn default() -> Home {
        Home::Spot(if UP { Spot::TopRight } else { Spot::BottomRight })
    }
}

impl Home {
    /// The middle of the face there on the screen `a`.
    pub fn middle(self, a: Area) -> (f64, f64) {
        let (x, y) = match self {
            Home::Spot(s) => {
                let (x, y) = s.part();
                (x, if UP { 1.0 - y } else { y })
            }
            Home::At(x, y) => (x, y),
        };
        let edge = EDGE + SIZE / 2.0;
        let on = |part: f64, from: f64, len: f64| from + (part * len).clamp(edge, (len - edge).max(edge));
        (on(x, a.x, a.w), on(y, a.y, a.h))
    }

    fn file() -> std::path::PathBuf {
        crate::datadir::dir().join("pet.json")
    }

    pub fn load() -> Home {
        std::fs::read_to_string(Self::file()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    /// Kept for the next start; the face on the screen goes there in a second.
    pub fn keep(self) -> Result<(), String> {
        let text = serde_json::to_string(&self).map_err(|e| e.to_string())?;
        crate::datadir::write_whole(&Self::file(), text.as_bytes(), false).map_err(|e| e.to_string())
    }
}

/// What a face held at `at` would have for its home if it were let go now: the place with a
/// name if one is near, or else right there.
pub fn near(at: (f64, f64), a: Area) -> Home {
    let far = |s: &Spot| {
        let m = Home::Spot(*s).middle(a);
        (m.0 - at.0).hypot(m.1 - at.1)
    };
    match Spot::ALL.into_iter().min_by(|p, q| far(p).total_cmp(&far(q))) {
        Some(s) if far(&s) < PULL => Home::Spot(s),
        _ => Home::At((at.0 - a.x) / a.w, (at.1 - a.y) / a.h),
    }
}

/// Which of the far edges are nearer to `at` than the opposite ones: the plate unfolds
/// away from them.
pub fn sides(at: (f64, f64), a: Area) -> (bool, bool) {
    (at.0 > a.x + a.w / 2.0, at.1 > a.y + a.h / 2.0)
}

/// Where the plate of size `w` × `h` lies with the face at `c`: it unfolds away from the
/// edges that are near (`far`, as `sides` gives them) and never leaves `area`.
pub fn plate_at(c: (f64, f64), (w, h): (f64, f64), far: (bool, bool), area: Area) -> (f64, f64) {
    let half = SIZE / 2.0;
    let from = |c: f64, own: f64, far: bool| if far { c + half - own } else { c - half };
    let keep = |v: f64, from: f64, len: f64, own: f64| v.min(from + len - own).max(from);
    (keep(from(c.0, w, far.0), area.x, area.w, w), keep(from(c.1, h, far.1), area.y, area.h, h))
}

/// The size of the plate and how far the line and the pill are there, 0..1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Form {
    pub w: f64,
    pub h: f64,
    pub line: f64,
    pub pill: f64,
}

/// At rest: the face and the microphone.
pub const REST: Form = Form { w: INSET + SMALL + 8.0 + KNOB + 10.0, h: SIZE, line: 0.0, pill: 0.0 };

impl Form {
    /// The unfolded line with text of this height in it.
    pub fn open(tall: f64) -> Form {
        Form { w: WIDE, h: tall + SIZE - 18.0, line: 1.0, pill: 0.0 }
    }

    /// The pill with `words` of this width; with the loudness and the stop button while it hears.
    pub fn pill(words: f64, hears: bool) -> Form {
        let tail = if hears { 12.0 + BARS.0 + 12.0 + KNOB + 10.0 } else { 20.0 };
        Form { w: INSET + SMALL + 10.0 + words.min(WORDS) + tail, h: SIZE, line: 0.0, pill: 1.0 }
    }

    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub fn whole(words: f64, tall: f64) -> Form {
        Form { w: INSET + SMALL + 10.0 + words + 20.0, h: tall.clamp(18.0, READ_TALL) + SIZE - 18.0, line: 0.0, pill: 1.0 }
    }

    /// A step of the way to `to`, `k` of what is left.
    pub fn toward(self, to: Form, k: f64) -> Form {
        Form { w: go(self.w, to.w, k, 0.5), h: go(self.h, to.h, k, 0.5), line: go(self.line, to.line, k, 0.02), pill: go(self.pill, to.pill, k, 0.02) }
    }
}

/// A step from `a` to `b`, `k` of what is left; from closer than `near` right to the end.
pub fn go(a: f64, b: f64, k: f64, near: f64) -> f64 {
    if (b - a).abs() < near { b } else { a + (b - a) * k }
}

/// How high the bar number `k` is for a loudness of 0..1; `t` keeps the bars from standing
/// like a fence.
pub fn bar(k: usize, level: f64, t: f64) -> f64 {
    let own = 0.65 + 0.35 * (t * 9.0 + k as f64 * 1.9).sin();
    4.0 + (BARS.1 - 4.0) * level.clamp(0.0, 1.0) * own
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Area = Area { x: 0.0, y: 0.0, w: 1440.0, h: 860.0 };

    #[test]
    fn long_words_open_at_a_click_and_wait_for_the_reader() {
        let cut = |t: &str| t.len() > 5;
        let mut r = Reading::default();
        assert_eq!(r.says(Some("short"), cut, true, false).as_deref(), Some("short"));
        assert!(!r.click(), "all of it is seen already");
        assert_eq!(r.says(None, cut, true, false), None);

        r.says(Some("long words"), cut, false, false);
        assert_eq!(r.says(None, cut, false, false), None, "nobody reads them");

        r.says(Some("long words"), cut, true, false);
        assert_eq!(r.says(None, cut, true, false).as_deref(), Some("long words"), "the pointer holds them");
        assert!(r.click() && r.whole());
        assert_eq!(r.says(None, cut, false, false).as_deref(), Some("long words"));
        r.left = Instant::now().checked_sub(READ);
        assert_eq!(r.says(None, cut, false, false), None, "the reader has gone");
        assert!(!r.whole());

        r.says(Some("long words"), cut, true, false);
        assert!(r.click() && r.click() && !r.holds(), "the second click folds them up");

        r.says(Some("long words"), cut, true, false);
        r.click();
        assert_eq!(r.says(None, cut, true, true), None, "a new command is heard");
        assert!(!r.holds());
    }

    #[test]
    fn the_plate_grows_with_the_words_up_to_a_bound() {
        assert_eq!(Form::pill(5000.0, false).w, Form::pill(WORDS, false).w);
        assert_eq!(Form::whole(READ_WIDE, 18.0).h, SIZE);
        assert_eq!(Form::whole(READ_WIDE, 5000.0).h, READ_TALL + SIZE - 18.0);
        assert!(Form::whole(READ_WIDE, 90.0).w <= WIDE);
    }

    #[test]
    fn it_stays_where_it_is_let_go_and_sticks_to_the_places_nearby() {
        let (x, y) = Home::Spot(Spot::Top).middle(AREA);
        assert_eq!(near((x + 20.0, y - 15.0), AREA), Home::Spot(Spot::Top));
        assert_eq!(near((0.0, 5.0), AREA).middle(AREA).0, EDGE + SIZE / 2.0, "not over the edge");
        let free = (500.0, 400.0);
        let (x, y) = near(free, AREA).middle(AREA);
        assert!((x - free.0).hypot(y - free.1) < 0.001, "{x} {y}");
        // whatever is kept comes back the same, and the old files still say where it was
        for h in Spot::ALL.map(Home::Spot).into_iter().chain([Home::At(0.25, 0.5)]) {
            assert_eq!(serde_json::from_str::<Home>(&serde_json::to_string(&h).unwrap()).unwrap(), h);
        }
        assert_eq!(serde_json::from_str::<Home>("[0.25,0.5]").unwrap(), Home::At(0.25, 0.5));
    }

    #[test]
    fn the_button_has_its_own_recording() {
        let mut t = Turn::default();
        assert!(!t.by_button(true), "the key");
        assert!(!t.by_button(false));
        t.press();
        assert!(t.by_button(false), "the microphone is about to start");
        assert!(t.by_button(true));
        assert!(!t.by_button(false), "over");
        assert!(!t.by_button(true), "the next word is the key's again");
    }

    #[test]
    fn it_listens_first_and_then_shows_the_work() {
        let busy = Work { busy: true, out: true, ..Work::default() };
        assert_eq!(look(Dots::Listening, true, false, &busy), Dots::Listening, "also in the middle of a task");
        assert_eq!(look(Dots::Ready, true, true, &busy), Dots::Problem);
        assert_eq!(look(Dots::Ready, false, false, &busy), Dots::Thinking);
        assert_eq!(look(Dots::Ready, false, false, &Work { busy: true, ..Work::default() }), Dots::Thinking);
        assert_eq!(look(Dots::Ready, false, false, &Work { busy: true, asks: true, ..Work::default() }), Dots::Question);
        let end = |bad, done| Work { end: Some((bad, String::new())), done, ..Work::default() };
        assert_eq!(look(Dots::Ready, false, false, &end(false, true)), Dots::Done);
        assert_eq!(look(Dots::Ready, false, false, &end(true, false)), Dots::Problem);
        assert_eq!(look(Dots::Ready, false, false, &end(false, false)), Dots::Ready, "stopped by the person");
    }

    #[test]
    fn it_flies_into_the_icon_and_back() {
        let mut gone = 0.0;
        for _ in 0..30 {
            gone = fly(gone, true, 1.0 / 60.0, false);
        }
        assert_eq!(gone, 1.0);
        assert_eq!(on_the_way((10.0, 10.0), (90.0, 50.0), gone), ((90.0, 50.0), 0.4, 0.0));
        for _ in 0..30 {
            gone = fly(gone, false, 1.0 / 60.0, false);
        }
        assert_eq!(on_the_way((10.0, 10.0), (90.0, 50.0), gone), ((10.0, 10.0), 1.0, 1.0));
        assert_eq!(fly(0.0, true, 0.01, true), 1.0, "at once for who asked for less motion");
    }

    #[test]
    fn the_icon_takes_it_and_lets_it_out() {
        let mut den = Den::default();
        assert_eq!(den.door(), None);
        assert!(!den.takes((0.0, 0.0)), "no icon yet");
        den.icon = (1000.0, 876.0, 30.0, 24.0);
        assert_eq!(den.door(), Some((1015.0, 888.0)));
        assert!(den.takes((995.0, 880.0)) && !den.takes((960.0, 880.0)));
        den.panel = Some((1080.0, 800.0));
        assert_eq!(den.door(), Some((1080.0, 800.0)));
        call(Call::Line("о".into()));
        call(Call::Line("т".into()));
        assert_eq!(called(), Some(Call::Line("от".into())), "no letter is lost");
        assert_eq!(called(), None);
    }

    #[test]
    fn thrown_it_flies_on_and_put_down_it_stays() {
        assert_eq!(thrown((500.0, 400.0), (100.0, 50.0)), (500.0, 400.0));
        let (x, y) = thrown((500.0, 400.0), (2000.0, 0.0));
        assert_eq!((x, y), (740.0, 400.0));
    }

    #[test]
    fn it_unfolds_away_from_the_edges_and_stays_on_the_screen() {
        let c = Home::default().middle(AREA);
        let far = sides(c, AREA);
        assert_eq!(far, (true, true), "the corner at the right, above on macOS and below on Windows");
        let (x, y) = plate_at(c, (WIDE, 120.0), far, AREA);
        assert_eq!(x + WIDE, c.0 + SIZE / 2.0, "the corner with the face stays");
        assert_eq!(y + 120.0, c.1 + SIZE / 2.0);
        for c in [(0.0, 0.0), (AREA.w, AREA.h), (700.0, 400.0)] {
            for far in [(true, true), (false, false)] {
                let (x, y) = plate_at(c, (WIDE, 200.0), far, AREA);
                assert!(x >= 0.0 && y >= 0.0 && x + WIDE <= AREA.w && y + 200.0 <= AREA.h, "{c:?} {far:?}: {x} {y}");
            }
        }
    }

    #[test]
    fn it_keeps_its_place_on_a_screen_of_another_size() {
        let other = Area { x: 1440.0, y: 0.0, w: 1920.0, h: 1080.0 };
        assert_eq!(Home::At(0.5, 0.25).middle(other), (1440.0 + 960.0, 270.0));
    }

    #[test]
    fn every_change_of_form_comes_to_its_end() {
        let to = Form::open(56.0);
        let mut f = REST;
        for _ in 0..60 {
            f = f.toward(to, 0.25);
        }
        assert_eq!(f, to);
    }

    #[test]
    fn words_join_only_what_is_being_typed() {
        OPEN.store(true, Ordering::Relaxed);
        DRAFT.store(false, Ordering::Relaxed);
        assert!(!takes("open Notes"), "an empty line: a command of its own");
        DRAFT.store(true, Ordering::Relaxed);
        assert!(takes(" and add milk "));
        assert!(takes("and bread"));
        OPEN.store(false, Ordering::Relaxed);
        assert!(!takes("open Notes"), "folded up");
        assert_eq!(said("open Notes").as_deref(), Some(" and add milk and bread"));
        assert_eq!(said("open Notes"), None);
    }
}
