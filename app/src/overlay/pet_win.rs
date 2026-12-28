//! Figaro at hand on Windows: a small round face over every program, in the ear's process.
//! A click on it, or Ctrl+Alt+Space at the pointer, unfolds a line to type or paste a command
//! in; while it hears, it is a pill with the loudness and a stop button. It does what `pet`
//! does on macOS, and `pet_view` draws it.
//!
//! The window is see-through and always of one size, so that only its picture changes; where
//! nothing is drawn, clicks go through to what is behind. It takes the keyboard only for the
//! line, gives it back to the program that had it, and screen captures leave it out, so the
//! agent never sees it. The person always talks to the face; for the work itself it flies to the
//! place of the first deed and turns into the agent's cursor, and comes back afterwards.

use super::dots::Dots;
use super::face;
use super::figure::{Figure, Flow};
use super::hand::{self, go, plate_at, sides, Area, Form, Home, Wish, AWAY, DRAFT, GUEST, MARGIN, OPEN, REST, SIZE, TOLD, Turn, VOICE, Work};
use super::pet_view::{self, Press, Show, WINDOW};
use super::tray::State;
use crate::desktop::unfilmed;
use crate::tr;
use cpui::{Bitmap, Options, Ui, Window};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, HMONITOR, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, VK_SPACE};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, GetCursorPos, GetForegroundWindow, GetWindowLongW, GetWindowRect, GetWindowThreadProcessId, SetForegroundWindow, SetWindowLongW, SetWindowPos, SystemParametersInfoW, GWL_EXSTYLE, HWND_TOPMOST, SPI_GETCLIENTAREAANIMATION,
    SWP_NOACTIVATE, SWP_NOSIZE, WS_EX_NOACTIVATE,
};

/// `unfilmed::PLATE` finds the window by it.
const TITLE: &str = "Figaro at hand";
/// From one picture to the next: while something moves, while it only breathes, and out of sight.
const FAST: Duration = Duration::from_millis(16);
const SLOW: Duration = Duration::from_millis(33);
const UNSEEN: Duration = Duration::from_millis(250);

pub const HOTKEY: i32 = 1;
static SUMMONED: AtomicBool = AtomicBool::new(false);

/// Takes Ctrl+Alt+Space in every program, or gives it back; Alt+Shift+Space if another program
/// has that one. It is the second choice, as Alt+Shift changes the keyboard's language. The
/// messages come to the thread that calls this.
pub fn summon_by_keys(on: bool) {
    // SAFETY: plain values; a null window ties the keys to this thread.
    unsafe {
        if !on {
            UnregisterHotKey(std::ptr::null_mut(), HOTKEY);
        } else if ![MOD_CONTROL | MOD_ALT, MOD_ALT | MOD_SHIFT].iter().any(|with| RegisterHotKey(std::ptr::null_mut(), HOTKEY, with | MOD_NOREPEAT, VK_SPACE as u32) != 0) {
            eprintln!("pet: Ctrl+Alt+Space and Alt+Shift+Space belong to other programs");
        }
    }
}

/// The keys were pressed.
pub fn summon() {
    GUEST.store(true, Ordering::Relaxed);
    SUMMONED.store(true, Ordering::Relaxed);
}

pub fn window() -> Window {
    Window::named("pet")
}

pub fn options() -> Options {
    Options::new(TITLE).size(WINDOW.0 as f32, WINDOW.1 as f32).decorations(false).resizable(false).transparent(true).always_on_top(true).skip_taskbar(true).focused(false)
}

/// A screen: what of it windows may use, in its own points, and how many pixels a point has.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Screen {
    monitor: HMONITOR,
    area: Area,
    k: f64,
}

/// The pointer, in pixels.
fn pointer() -> (i32, i32) {
    let mut p = POINT { x: 0, y: 0 };
    // SAFETY: `p` is a POINT on the stack that the call fills in.
    unsafe { GetCursorPos(&mut p) };
    (p.x, p.y)
}

fn screen_at((x, y): (i32, i32)) -> Option<Screen> {
    // SAFETY: `mi` has its size set and `dx`, `dy` live on the stack, as the calls ask;
    // the monitor handle comes from the system.
    unsafe {
        let monitor = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(monitor, &mut mi) == 0 {
            return None;
        }
        let (mut dx, mut dy) = (96, 96);
        GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        let k = dx.max(96) as f64 / 96.0;
        let r = mi.rcWork;
        Some(Screen { monitor, area: Area { x: r.left as f64 / k, y: r.top as f64 / k, w: (r.right - r.left) as f64 / k, h: (r.bottom - r.top) as f64 / k }, k })
    }
}

/// Windows Settings → Accessibility → Visual effects → Animation effects is off.
fn calm() -> bool {
    let mut on: i32 = 1;
    // SAFETY: this query writes one BOOL (an i32) to the pointer.
    unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, &mut on as *mut i32 as *mut _, 0) };
    on == 0
}

/// Our own window; it is there before it is first shown.
fn find() -> Option<HWND> {
    let title: Vec<u16> = TITLE.encode_utf16().chain([0]).collect();
    let mut after: HWND = std::ptr::null_mut();
    // SAFETY: `title` is NUL-terminated and outlives the calls; `pid` lives on the stack.
    unsafe {
        loop {
            after = FindWindowExW(std::ptr::null_mut(), after, std::ptr::null(), title.as_ptr());
            if after.is_null() {
                return None;
            }
            let mut pid = 0;
            GetWindowThreadProcessId(after, &mut pid);
            if pid == GetCurrentProcessId() {
                return Some(after);
            }
        }
    }
}

pub struct Pet {
    hwnd: Option<HWND>,
    /// The engine's frames leave the window out. On an old Windows they cannot: there it is out
    /// of sight while the agent works.
    secret: bool,
    /// Recorders have it: the person films Figaro at work.
    filmed: bool,
    screen: Screen,
    looked: Option<Instant>,
    /// Since when the pointer is on another screen.
    other: Option<Instant>,
    home: Home,
    /// It lives on the screen, by the settings, and when they were read.
    stays: bool,
    read: Option<Instant>,
    /// Called: it stays here until it is folded up.
    called: Option<(f64, f64)>,
    /// The middle of the face, in the points of `screen`: where it is, and its place at home.
    at: (f64, f64),
    base: (f64, f64),
    /// How far out of sight it is, 0..1.
    gone: f64,
    /// The cursor is shown at all: else there is nothing to make way for.
    shows: bool,
    /// The pointer is on it, 0..1.
    warm: f64,
    face: Option<(Figure, f64, Bitmap)>,
    far: (bool, bool),
    /// Held by the mouse: from its middle to the pointer, and where the pointer was.
    held: Option<((f64, f64), (f64, f64), bool)>,
    /// How fast the hand moves it, points a second.
    speed: (f64, f64),
    form: Form,
    tall: f64,
    /// How the last look and the last words began.
    look: (Dots, Instant),
    text: (String, Instant),
    turn: Turn,
    level: f64,
    /// The colour and the waves, on the way to the look's.
    flow: Flow,
    alpha: f64,
    calm: (bool, Option<Instant>),
    born: Instant,
    ticked: Instant,
    /// Where the pointer was seen last, and when it moved.
    pointer: ((i32, i32), Instant),
    opened: Instant,
    /// Frames for which the line still asks for the keyboard.
    fresh: u8,
    /// The program the person works in: it has the keyboard again when the line is folded up.
    front: HWND,
    draft: String,
}

impl Pet {
    pub fn new() -> Pet {
        let now = Instant::now();
        let p = pointer();
        let screen = screen_at(p).unwrap_or(Screen { monitor: std::ptr::null_mut(), area: Area { x: 0.0, y: 0.0, w: 1440.0, h: 860.0 }, k: 1.0 });
        let home = Home::load();
        let at = home.middle(screen.area);
        Pet {
            hwnd: None,
            secret: true,
            filmed: false,
            screen,
            looked: None,
            other: None,
            home,
            stays: true,
            read: None,
            called: None,
            at,
            base: at,
            gone: 0.0,
            shows: true,
            warm: 0.0,
            face: None,
            far: sides(at, screen.area),
            held: None,
            speed: (0.0, 0.0),
            form: REST,
            tall: 18.0,
            look: (Dots::Ready, now),
            text: (String::new(), now),
            turn: Turn::default(),
            level: 0.0,
            flow: Flow::of(Dots::Ready, 0.0, 0.0, 0.0),
            alpha: 1.0,
            calm: (false, None),
            born: now,
            ticked: now,
            pointer: (p, now),
            opened: now,
            fresh: 0,
            front: std::ptr::null_mut(),
            draft: String::new(),
        }
    }

    /// The window is closed: the next one is another.
    pub fn closed(&mut self) {
        OPEN.store(false, Ordering::Relaxed);
        (self.hwnd, self.held, self.called, self.form) = (None, None, None, REST);
    }

    fn spot(&self, (x, y): (i32, i32)) -> (f64, f64) {
        (x as f64 / self.screen.k, y as f64 / self.screen.k)
    }

    fn unfold(&mut self, ui: &mut Ui<'_>) {
        if !OPEN.swap(true, Ordering::Relaxed) {
            self.opened = Instant::now();
        }
        self.fresh = 12;
        self.activating(true);
        ui.focus_window();
    }

    fn fold(&mut self) {
        self.called = None;
        if OPEN.swap(false, Ordering::Relaxed) {
            // SAFETY: window handles from the system; a stale one only makes the call fail.
            unsafe {
                if self.hwnd == Some(GetForegroundWindow()) && !self.front.is_null() {
                    SetForegroundWindow(self.front);
                }
            }
            self.activating(false);
        }
    }

    /// Whether a click on the window makes it the active one. The library sets the window's
    /// styles anew now and then, so this is looked at on every frame.
    fn activating(&self, on: bool) {
        let Some(hwnd) = self.hwnd else { return };
        // SAFETY: our own window's handle; only its extended style bits change.
        unsafe {
            let was = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
            let style = if on { was & !WS_EX_NOACTIVATE } else { was | WS_EX_NOACTIVATE };
            if style != was {
                SetWindowLongW(hwnd, GWL_EXSTYLE, style as i32);
            }
        }
    }

    /// One frame of the window.
    pub fn ui(&mut self, ui: &mut Ui<'_>, now: &State) -> Option<Wish> {
        if self.hwnd.is_none() {
            self.hwnd = find();
            if let Some(h) = self.hwnd {
                (self.secret, self.filmed) = (unfilmed::share(h, false), false);
            }
        }
        let dt = self.ticked.elapsed().as_secs_f64().min(0.1);
        self.ticked = Instant::now();
        if self.calm.1.is_none_or(|t| t.elapsed() > Duration::from_secs(2)) {
            self.calm = (calm(), Some(Instant::now()));
        }
        if self.read.is_none_or(|t| t.elapsed() > Duration::from_secs(1)) {
            self.read = Some(Instant::now());
            let prefs = crate::engine::prefs::EnginePrefs::load();
            (self.stays, self.shows) = (prefs.face_stays(), prefs.overlay);
            let film = self.secret && prefs.recorded && unfilmed::sure();
            if let Some(h) = self.hwnd.filter(|_| film != self.filmed) {
                self.filmed = film;
                unfilmed::share(h, film);
            }
            if self.held.is_none() {
                // it may have been sent elsewhere from the settings
                self.home = Home::load();
            }
        }
        if self.text.0 != now.text {
            self.text = (now.text.clone(), Instant::now());
        }
        let mut work = hand::work();
        work.out &= self.shows;
        // a question is for the person to answer, here as well: the agent touches nothing then
        let works = work.busy && !work.asks;
        let voice = VOICE.load(Ordering::Relaxed) || now.look == Dots::Listening;
        let look = hand::look(now.look, voice && now.look != Dots::Problem, false, &work);
        if self.look.0 != look {
            self.look = (look, Instant::now());
        }
        // SAFETY: no arguments.
        let front = unsafe { GetForegroundWindow() };
        if !front.is_null() && Some(front) != self.hwnd {
            self.front = front;
        }
        let p = pointer();
        if p != self.pointer.0 {
            self.pointer = (p, Instant::now());
        }
        if let Some(said) = hand::said(&self.draft) {
            self.draft.push_str(&said);
        }

        let by_button = self.turn.by_button(voice);
        let hears = now.look == Dots::Listening;
        // a word to it brings it back from the work for that long
        let out = work.out && !voice;
        let aside = works || self.gone > 0.0;

        let mut wish = None;
        let called = hand::called().is_some();
        if called {
            GUEST.store(true, Ordering::Relaxed);
        }
        if (SUMMONED.swap(false, Ordering::Relaxed) || called) && !works {
            if OPEN.load(Ordering::Relaxed) {
                self.fold();
            } else {
                self.screen = screen_at(p).unwrap_or(self.screen);
                self.called = Some(self.spot(p));
                self.unfold(ui);
                if voice {
                    // the key to speak with may be one of those that call the line
                    wish = Some(Wish::Forget);
                }
            }
        }
        // the agent may type and click now: none of that is for the line
        if works {
            self.fold();
        }
        ui.set_click_through(aside);
        // up quickly but not at a bound, down slowly
        let loud = now.level as f64;
        self.level = if loud > self.level { self.level + (loud - self.level) * (1.0 - (-dt * 30.0).exp()) } else { loud.max(self.level * 0.9) };
        let to = Flow::of(self.look.0, if self.calm.0 { 100.0 } else { self.look.1.elapsed().as_secs_f32() }, self.level as f32, self.warm as f32);
        self.flow = self.flow.toward(to, 1.0 - (-dt * 14.0).exp() as f32);
        let moved = self.settle(ui, &work, (hears, by_button), out, dt);

        let open = OPEN.load(Ordering::Relaxed);
        self.activating(open);
        let t = self.born.elapsed().as_secs_f64();
        let pose = if self.calm.0 {
            face::STILL
        } else {
            let at = self.spot(p);
            let gaze = (face::MIDDLE.0 + 2.0 * (at.0 - self.at.0) as f32, face::MIDDLE.1 + 2.0 * (at.1 - self.at.1) as f32);
            face::pose(t as f32, look, self.level as f32, Some(gaze))
        };
        let lifted = self.held.is_some_and(|(_, _, moved)| moved);
        let pose = if lifted { face::Pose { big: 1.25, look: (0.0, 0.0), ..pose } } else { pose };
        let over = {
            let at = self.spot(p);
            !aside && (at.0 - self.at.0).hypot(at.1 - self.at.1) < SIZE / 2.0
        };
        self.warm = go(self.warm, if over || lifted { 1.0 } else { 0.0 }, 1.0 - (-dt * 14.0).exp(), 0.02);
        let since = if self.calm.0 { 100.0 } else { self.look.1.elapsed().as_secs_f32() };
        let figure = Figure { look, since, t: if self.calm.0 { 0.0 } else { t as f32 }, flow: self.flow, pose, room: 0.2 }.rounded();
        if self.face.as_ref().is_none_or(|(f, k, _)| (*f, *k) != (figure, self.screen.k)) {
            self.face = Some((figure, self.screen.k, pet_view::portrait(&figure, self.screen.k)));
        }
        let Some((_, _, picture)) = &self.face else { return wish };
        let says = self.says(&work, hears, by_button);
        let words = says.as_deref().unwrap_or_default();
        let show = Show { form: self.form, far: self.far, face: picture, hears: hears && (by_button || open), level: self.level, t, words, alpha: self.alpha, fresh: self.fresh > 0 };
        self.fresh = self.fresh.saturating_sub(1);
        let (press, tall) = pet_view::view(ui, &show, &mut self.draft);
        self.tall = tall;
        match press {
            Some(Press::Send) => {
                let text = self.draft.trim().to_string();
                if !text.is_empty() {
                    self.draft.clear();
                    self.fold();
                    wish = Some(Wish::Say(text));
                }
            }
            Some(Press::Fold) => self.fold(),
            Some(Press::Talk) => {
                // with nothing typed it is a command of its own: the pill is enough
                if self.draft.trim().is_empty() {
                    self.fold();
                }
                self.turn.press();
                wish = Some(Wish::Mic(true));
            }
            Some(Press::Hush) => wish = Some(Wish::Mic(false)),
            Some(Press::Grab) if self.held.is_none() && !aside => {
                let s = self.spot(p);
                self.held = Some(((self.at.0 - s.0, self.at.1 - s.1), s, false));
                self.speed = (0.0, 0.0);
            }
            // down and up between two frames: nothing was seen to hold it
            Some(Press::Tap) if self.held.is_none() && !aside => self.unfold(ui),
            _ => {}
        }
        self.drag(ui, p, dt);
        let empty = self.draft.trim().is_empty();
        DRAFT.store(!empty, Ordering::Relaxed);
        // a click elsewhere: what is typed stays in sight, an empty line has no use
        if OPEN.load(Ordering::Relaxed) && empty && !ui.window_focused() && self.opened.elapsed() > Duration::from_millis(500) {
            self.fold();
        }
        // what it was called for is over
        if !OPEN.load(Ordering::Relaxed) && !voice && !by_button && wish.is_none() && self.held.is_none() && !self.turn.pending() {
            GUEST.store(false, Ordering::Relaxed);
        }
        let lively = self.look.1.elapsed() < Duration::from_millis(1500) || self.warm > 0.0;
        let quick = moved || hears || lively || self.held.is_some() || self.fresh > 0;
        ui.request_repaint_after(if quick { FAST } else if self.alpha == 0.0 { UNSEEN } else { SLOW });
        wish
    }

    /// Follows the mouse that holds it; a click without a move unfolds the line.
    fn drag(&mut self, ui: &mut Ui<'_>, p: (i32, i32), dt: f64) {
        let Some((from, start, moved)) = self.held else { return };
        let s = self.spot(p);
        let moved = moved || (s.0 - start.0).hypot(s.1 - start.1) > 4.0;
        if ui.input().down {
            self.held = Some((from, start, moved));
            if moved {
                // near a place it already sticks to it, so letting go changes nothing
                let to = hand::near((s.0 + from.0, s.1 + from.1), self.screen.area).middle(self.screen.area);
                let before = self.base;
                // a little behind the hand, so that it glides into a place instead of jumping
                let k = 1.0 - (-dt * 34.0).exp();
                self.base = (go(before.0, to.0, k, 0.1), go(before.1, to.1, k, 0.1));
                self.at = self.base;
                if dt > 0.0 {
                    let now = ((self.base.0 - before.0) / dt, (self.base.1 - before.1) / dt);
                    self.speed = (self.speed.0 * 0.6 + now.0 * 0.4, self.speed.1 * 0.6 + now.1 * 0.4);
                }
            }
            return;
        }
        self.held = None;
        if !moved {
            return self.unfold(ui);
        }
        // it stays where it was put, also on the other screens
        self.home = hand::near(hand::thrown((s.0 + from.0, s.1 + from.1), self.speed), self.screen.area);
        if !self.stays && !hand::work().asks {
            self.stays = true;
            let prefs = crate::engine::prefs::EnginePrefs { face: Some(true), ..crate::engine::prefs::EnginePrefs::load() };
            if let Err(e) = prefs.save() {
                eprintln!("pet: {}", e);
            }
        }
        if let Err(e) = self.home.keep() {
            eprintln!("pet: {}", e);
        }
        self.called = None;
    }

    /// Goes to the other screen at once: its points may be of another size.
    fn change(&mut self, to: Screen) {
        let p = self.spot(self.pointer.0);
        (self.screen, self.other) = (to, None);
        match &mut self.held {
            Some((from, start, _)) => {
                let now = (self.pointer.0 .0 as f64 / to.k, self.pointer.0 .1 as f64 / to.k);
                *start = (start.0 - p.0 + now.0, start.1 - p.1 + now.1);
                self.at = (now.0 + from.0, now.1 + from.1);
            }
            None => {
                self.base = self.home.middle(to.area);
                self.at = self.base;
            }
        }
    }

    /// The words on the pill, if it has any now.
    fn says(&self, work: &Work, hears: bool, by_button: bool) -> Option<String> {
        if hears {
            // the waves say it when the key is held; what the button began needs a button to end it
            return by_button.then(|| tr!("Listening").into());
        }
        if work.asks {
            return Some(self.text.0.clone());
        }
        let news = matches!(self.look.0, Dots::Thinking | Dots::Problem) && !work.busy && self.text.1.elapsed() < TOLD;
        work.end.as_ref().map(|(_, t)| t.clone()).or_else(|| news.then(|| self.text.0.clone()))
    }

    /// Moves and grows a step towards what it has to be now; says whether there is more to do.
    fn settle(&mut self, ui: &mut Ui<'_>, work: &Work, (hears, by_button): (bool, bool), out: bool, dt: f64) -> bool {
        let open = OPEN.load(Ordering::Relaxed);
        let dragged = self.held.is_some_and(|(_, _, moved)| moved);
        if dragged || self.looked.is_none_or(|t| t.elapsed() > Duration::from_millis(200)) {
            self.looked = Some(Instant::now());
            if let Some(s) = screen_at(self.pointer.0) {
                if s.monitor == self.screen.monitor {
                    // the taskbar or the scale may have changed
                    (self.screen, self.other) = (s, None);
                } else if dragged || (!open && self.other.get_or_insert_with(Instant::now).elapsed() > Duration::from_millis(400)) {
                    // passing through another screen is not yet working there
                    self.change(s);
                }
            }
        }
        let to = if open {
            Form::open(self.tall)
        } else if let Some(says) = self.says(work, hears, by_button) {
            Form::pill(pet_view::width(ui, &says), hears)
        } else {
            REST
        };
        let calm = self.calm.0;
        let step = |rate: f64| if calm { 1.0 } else { 1.0 - (-dt * rate).exp() };
        let before = (self.form, self.at, self.alpha, self.gone);
        self.form = self.form.toward(to, step(18.0));
        self.gone = hand::fly(self.gone, out, dt, calm);
        if !dragged {
            let home = self.called.unwrap_or_else(|| self.home.middle(self.screen.area));
            let k = step(13.0);
            self.base = (go(self.base.0, home.0, k, 0.5), go(self.base.1, home.1, k, 0.5));
            self.at = self.base;
            if self.form.w < REST.w + 2.0 {
                self.far = sides(home, self.screen.area);
            }
        }
        let quiet = !open && self.look.0 == Dots::Ready && work.end.is_none() && self.held.is_none();
        let idle = (work.busy && !work.asks && !self.secret) || (quiet && self.pointer.1.elapsed() > AWAY);
        self.alpha = go(self.alpha, if idle { 0.0 } else { 1.0 - self.gone }, step(if idle { 4.0 } else { 18.0 }), 0.02);
        self.place();
        before != (self.form, self.at, self.alpha, self.gone) || self.form != to
    }

    /// Puts the window where the plate's corner with the face is in the window's own corner.
    fn place(&mut self) {
        let Some(hwnd) = self.hwnd else { return };
        let Form { w, h, .. } = self.form;
        let (x, y) = plate_at(self.at, (w, h), self.far, self.screen.area);
        let corner = |v: f64, own: f64, all: f64, far: bool| if far { v + own + MARGIN - all } else { v - MARGIN };
        let px = |v: f64| (v * self.screen.k).round() as i32;
        let to = (px(corner(x, w, WINDOW.0, self.far.0)), px(corner(y, h, WINDOW.1, self.far.1)));
        // SAFETY: our own window's handle, and `r` is a RECT on the stack the call fills in.
        unsafe {
            // asked every time: the system moves it too, when the scale of the screen changes
            let mut r: RECT = std::mem::zeroed();
            if GetWindowRect(hwnd, &mut r) != 0 && (r.left, r.top) != to {
                SetWindowPos(hwnd, HWND_TOPMOST, to.0, to.1, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
    }
}
