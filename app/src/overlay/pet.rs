//! Figaro at hand over every program: a small plate with its face and a microphone by the edge
//! of the screen. A click on it, or ⌥⇧Space at the pointer, unfolds a line to type or paste a
//! command in; while it hears, it shows the loudness and a stop button.
//! It moves to the screen the pointer is on, and can be dragged anywhere; near the corners,
//! the sides and the middle above it sticks to its place.
//! The window never makes our process the active one, so the program in front stays in front.
//! The key and the cursor do without it, so unless the person keeps it on the screen it is a
//! guest there: called to be typed to, it flies out of the icon in the menu bar, or out of the
//! panel under it, and goes back when the command is sent. Dropped on the icon it moves in,
//! pulled out of the panel it stays on the screen.
//! While it lives on the screen all talk goes through it: it listens, thinks and tells the
//! end. It is out of sight while the agent's cursor works and while a bubble with a question or
//! an answer (`menubar::note_view`, with the same face in it) is open.

use super::dots::Dots;
use super::figure::{self, Figure, Flow};
use super::hand::{self, go, plate_at, Area, Call, Form, Home, Wish, AWAY, BARS, CROSS, DRAFT, GUEST, HERE, INSET, KNOB, MARGIN, OPEN, READ_TALL, READ_WIDE, REST, ROUND, SIZE, SMALL, TALL, TOLD, Reading, Turn, VOICE, WIDE, WORDS, Work};
use super::menubar::{AnswerButton, STEP};
use super::{face, keys, mac};
use crate::engine::Rect;
use crate::logo;
use crate::tr;
use core_graphics::geometry::{CGPoint, CGRect, CGSize};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObjectProtocol, Sel};
use objc2::{define_class, msg_send, sel, ClassType, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSAccessibility, NSApplication, NSApplicationActivationOptions, NSAppearance, NSAppearanceCustomization, NSBackingStoreType, NSButton, NSCellImagePosition, NSColor, NSEvent, NSEventModifierFlags, NSFocusRingType, NSFont, NSFontWeightMedium, NSFontWeightSemibold, NSImage, NSImageScaling,
    NSImageSymbolConfiguration, NSImageView, NSLineBreakMode, NSPanel, NSRunningApplication, NSScreen, NSScrollView, NSTextField, NSTextInputClient, NSTextView, NSView, NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState, NSVisualEffectView, NSWindowCollectionBehavior, NSWindowStyleMask,
    NSWorkspace,
};
use objc2_foundation::{NSPoint, NSRange, NSRect, NSSize, NSString};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::time::{Duration, Instant};

/// What was pressed, for `tell`.
static PRESSED: AtomicU8 = AtomicU8::new(0);
const SEND: u8 = 1;
const FOLD: u8 = 2;
const TALK: u8 = 3;
const HUSH: u8 = 4;
/// The mouse went down on the face or the plate.
static GRABBED: AtomicBool = AtomicBool::new(false);

/// What goes on, as the icon in the menu bar knows it.
pub struct Now<'a> {
    pub look: Dots,
    pub level: f32,
    pub text: &'a str,
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}

define_class!(
    /// Takes the keyboard only while the line is unfolded.
    #[unsafe(super(NSPanel))]
    #[thread_kind = MainThreadOnly]
    #[name = "FigaroPetPanel"]
    struct PetPanel;

    impl PetPanel {
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key(&self) -> bool {
            OPEN.load(Ordering::Relaxed)
        }
    }
);

define_class!(
    /// The whole of it: everything but the line and the buttons is for clicking and dragging.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "FigaroPetView"]
    struct PetView;

    impl PetView {
        #[unsafe(method_id(hitTest:))]
        fn hit_test(&self, at: NSPoint) -> Option<Retained<NSView>> {
            // SAFETY: the superclass's own method.
            let hit: Option<Retained<NSView>> = unsafe { msg_send![super(self), hitTest: at] };
            hit.map(|v| if v.isKindOfClass(NSButton::class()) || v.isKindOfClass(NSTextView::class()) { v } else { self.retained() })
        }

        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&AnyObject>) -> bool {
            true
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _event: &NSEvent) {
            GRABBED.store(true, Ordering::Relaxed);
        }

        #[unsafe(method(send:))]
        fn send(&self, _sender: Option<&AnyObject>) {
            PRESSED.store(SEND, Ordering::Relaxed);
        }

        #[unsafe(method(fold:))]
        fn fold(&self, _sender: Option<&AnyObject>) {
            PRESSED.store(FOLD, Ordering::Relaxed);
        }

        #[unsafe(method(talk:))]
        fn talk(&self, _sender: Option<&AnyObject>) {
            PRESSED.store(TALK, Ordering::Relaxed);
        }

        #[unsafe(method(hush:))]
        fn hush(&self, _sender: Option<&AnyObject>) {
            PRESSED.store(HUSH, Ordering::Relaxed);
        }
    }
);

impl PetView {
    fn retained(&self) -> Retained<NSView> {
        use objc2::Message;
        (**self).retain()
    }
}

define_class!(
    /// The line. Return sends, Shift or Option with it begins a new line, Esc folds it up.
    #[unsafe(super(NSTextView))]
    #[thread_kind = MainThreadOnly]
    #[name = "FigaroPetLine"]
    struct Line;

    impl Line {
        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&AnyObject>) -> bool {
            true
        }

        #[unsafe(method(doCommandBySelector:))]
        fn command(&self, what: Sel) {
            if what == sel!(insertNewline:) && !NSEvent::modifierFlags_class().contains(NSEventModifierFlags::Shift) {
                PRESSED.store(SEND, Ordering::Relaxed);
            } else if what == sel!(cancelOperation:) {
                PRESSED.store(FOLD, Ordering::Relaxed);
            } else {
                // SAFETY: the superclass's own method.
                unsafe { msg_send![super(self), doCommandBySelector: what] }
            }
        }

        /// The text alone, whatever it looked like where it was copied.
        #[unsafe(method(paste:))]
        fn paste(&self, sender: Option<&AnyObject>) {
            // SAFETY: a standard action of every text view.
            unsafe { msg_send![self, pasteAsPlainText: sender] }
        }
    }
);

fn within(r: NSRect, p: NSPoint) -> bool {
    (r.origin.x..r.origin.x + r.size.width).contains(&p.x) && (r.origin.y..r.origin.y + r.size.height).contains(&p.y)
}

/// How loud it is, in four bars at the moment `t`.
fn bars(level: f64, t: f64) -> Option<Retained<NSImage>> {
    mac::picture(NSSize::new(BARS.0, BARS.1), |ctx| {
        ctx.set_rgb_fill_color(1.0, 1.0, 1.0, 1.0);
        for k in 0..4 {
            let (w, h) = (4.0, hand::bar(k, level, t));
            let at = CGRect::new(&CGPoint::new(k as f64 * 7.0, (BARS.1 - h) / 2.0), &CGSize::new(w, h));
            // two circles and what is between them
            let dot = |y: f64| CGRect::new(&CGPoint::new(at.origin.x, y), &CGSize::new(w, w));
            ctx.fill_ellipse_in_rect(dot(at.origin.y));
            ctx.fill_ellipse_in_rect(dot(at.origin.y + h - w));
            ctx.fill_rect(CGRect::new(&CGPoint::new(at.origin.x, at.origin.y + w / 2.0), &CGSize::new(w, h - w)));
        }
    })
}

/// A round button with a symbol.
fn knob(mtm: MainThreadMarker, root: &PetView, (symbol, size): (&str, f64), side: f64, (behind, front): (&NSColor, &NSColor), says: &str, action: Sel) -> Retained<AnswerButton> {
    // SAFETY: plain `init` of a view, and the selectors are the view's own methods.
    let b: Retained<AnswerButton> = unsafe { msg_send![AnswerButton::alloc(mtm), init] };
    b.setBordered(false);
    b.setFocusRingType(NSFocusRingType::None);
    b.setImagePosition(NSCellImagePosition::ImageOnly);
    let how = NSImageSymbolConfiguration::configurationWithPointSize_weight(size, unsafe { NSFontWeightSemibold });
    let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(&NSString::from_str(symbol), None);
    b.setImage(image.and_then(|i| i.imageWithSymbolConfiguration(&how)).as_deref());
    b.setContentTintColor(Some(front));
    b.setWantsLayer(true);
    if let Some(l) = b.layer() {
        l.setBackgroundColor(Some(&behind.CGColor()));
        l.setCornerRadius(side / 2.0);
    }
    b.setFrameSize(NSSize::new(side, side));
    b.setAccessibilityLabel(Some(&NSString::from_str(says)));
    b.setToolTip(Some(&NSString::from_str(says)));
    unsafe {
        b.setTarget(Some(root));
        b.setAction(Some(action));
    }
    root.addSubview(&b);
    b
}

pub struct Pet {
    window: Retained<PetPanel>,
    root: Retained<PetView>,
    glass: Retained<NSVisualEffectView>,
    shade: Retained<NSView>,
    face: Retained<NSImageView>,
    scroll: Retained<NSScrollView>,
    line: Retained<Line>,
    hint: Retained<NSTextField>,
    words: Retained<NSTextField>,
    bars: Retained<NSImageView>,
    mic: Retained<AnswerButton>,
    send: Retained<AnswerButton>,
    stop: Retained<AnswerButton>,
    cross: Retained<AnswerButton>,
    /// It lives on the screen, by the settings, and when they were read.
    stays: bool,
    read: Option<Instant>,
    /// It is on the screen now, or on its way there or back.
    on: bool,
    home: Home,
    /// It was called and is not folded up yet.
    guest: bool,
    /// The face is in a bubble now.
    covered: bool,
    /// Who had the keyboard before our panel took it.
    from: Option<Retained<NSRunningApplication>>,
    /// How far it is on its way into the icon or the panel, 0..1, and the door there.
    tucked: f64,
    door: (f64, f64),
    /// Called: it stays here until it is folded up.
    called: Option<(f64, f64)>,
    /// The part of the screen it may be on, and since when the pointer is on another one.
    area: Area,
    looked: Option<Instant>,
    other: Option<Instant>,
    /// The middle of the face: where it is, and its place at home.
    at: (f64, f64),
    base: (f64, f64),
    /// How far out of sight it is, 0..1.
    gone: f64,
    /// The cursor is shown at all: else there is nothing to make way for.
    shows: bool,
    /// The pointer is on it, 0..1.
    warm: f64,
    /// Which edges are near: the plate unfolds away from them.
    side: (bool, bool),
    /// Held by the mouse: from its middle to the pointer, where the pointer was, and whether it
    /// has moved.
    held: Option<((f64, f64), NSPoint, bool)>,
    /// How fast the hand moves it, points a second.
    speed: (f64, f64),
    /// Since when the pointer is on it.
    touched: Option<Instant>,
    form: Form,
    /// How the last look and the last words began.
    look: (Dots, Instant),
    text: (String, Instant),
    /// What the ear has to say, and whether that is trouble.
    told: Option<(bool, String)>,
    reading: Reading,
    turn: Turn,
    level: f64,
    /// The colour and the waves, on the way to the look's.
    flow: Flow,
    born: Instant,
    ticked: Instant,
    faced: Option<Instant>,
    drawn: Option<Figure>,
    /// Where the pointer was seen last, and when it moved.
    pointer: (NSPoint, Instant),
    opened: Instant,
}

impl Pet {
    pub fn new(mtm: MainThreadMarker) -> Pet {
        let size = NSSize::new(SIZE + 2.0 * MARGIN, SIZE + 2.0 * MARGIN);
        // SAFETY: plain creation of a window that Rust owns (not released when closed).
        let window: Retained<PetPanel> = unsafe {
            let w: Retained<PetPanel> = msg_send![PetPanel::alloc(mtm), initWithContentRect: NSRect::new(NSPoint::new(0.0, 0.0), size), styleMask: NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel, backing: NSBackingStoreType::Buffered, defer: false];
            w.setReleasedWhenClosed(false);
            w
        };
        window.setHidesOnDeactivate(false);
        window.setOpaque(false);
        window.setBackgroundColor(Some(&NSColor::clearColor()));
        window.setHasShadow(false);
        window.setLevel(mac::LEVEL);
        window.setCollectionBehavior(NSWindowCollectionBehavior::CanJoinAllSpaces | NSWindowCollectionBehavior::Stationary | NSWindowCollectionBehavior::FullScreenAuxiliary | NSWindowCollectionBehavior::IgnoresCycle);
        // dark on any wallpaper, as the face is always the same
        window.setAppearance(NSAppearance::appearanceNamed(&NSString::from_str("NSAppearanceNameDarkAqua")).as_deref());
        mac::share(&window);

        // SAFETY: plain `init` of a view.
        let root: Retained<PetView> = unsafe { msg_send![PetView::alloc(mtm), initWithFrame: NSRect::new(NSPoint::new(0.0, 0.0), size)] };
        root.setWantsLayer(true);
        window.setContentView(Some(&root));

        let nothing = rect(0.0, 0.0, SIZE, SIZE);
        let glass = NSVisualEffectView::initWithFrame(NSVisualEffectView::alloc(mtm), nothing);
        glass.setMaterial(NSVisualEffectMaterial::HUDWindow);
        glass.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
        glass.setState(NSVisualEffectState::Active);
        glass.setWantsLayer(true);
        let shade = NSView::initWithFrame(NSView::alloc(mtm), nothing);
        shade.setWantsLayer(true);
        if let Some(l) = shade.layer() {
            l.setBackgroundColor(Some(&NSColor::colorWithSRGBRed_green_blue_alpha(0.09, 0.09, 0.10, 0.72).CGColor()));
            l.setBorderColor(Some(&NSColor::colorWithSRGBRed_green_blue_alpha(1.0, 1.0, 1.0, 0.14).CGColor()));
            l.setBorderWidth(1.0);
        }
        for v in [&**glass, &shade] {
            if let Some(l) = v.layer() {
                l.setMasksToBounds(true);
            }
            root.addSubview(v);
        }

        let face = NSImageView::initWithFrame(NSImageView::alloc(mtm), nothing);
        face.setImageScaling(NSImageScaling::ScaleProportionallyUpOrDown);
        face.setAccessibilityLabel(Some(&NSString::from_str("Figaro")));
        root.addSubview(&face);

        let font = NSFont::systemFontOfSize(15.0);
        let label = |says: &str, color: &NSColor| {
            let l = NSTextField::labelWithString(&NSString::from_str(says), mtm);
            l.setFont(Some(&font));
            l.setTextColor(Some(color));
            l.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
            root.addSubview(&l);
            l
        };
        let white = NSColor::whiteColor();
        let hint = label(tr!("Talk or type"), &NSColor::colorWithSRGBRed_green_blue_alpha(1.0, 1.0, 1.0, 0.5));
        let words = label("", &white);
        words.setFont(Some(&NSFont::systemFontOfSize_weight(14.0, unsafe { NSFontWeightMedium })));
        if let Some(c) = words.cell() {
            c.setTruncatesLastVisibleLine(true);
        }

        // SAFETY: plain `init` of a view.
        let line: Retained<Line> = unsafe { msg_send![Line::alloc(mtm), initWithFrame: rect(0.0, 0.0, WIDE, 20.0)] };
        line.setRichText(false);
        line.setDrawsBackground(false);
        line.setFont(Some(&font));
        line.setTextColor(Some(&white));
        line.setInsertionPointColor(Some(&white));
        line.setAllowsUndo(true);
        line.setTextContainerInset(NSSize::new(0.0, 0.0));
        line.setVerticallyResizable(true);
        line.setHorizontallyResizable(false);
        line.setMaxSize(NSSize::new(f64::MAX, f64::MAX));
        line.setAutomaticQuoteSubstitutionEnabled(false);
        line.setAutomaticDashSubstitutionEnabled(false);
        line.setAccessibilityLabel(Some(&NSString::from_str(tr!("What to do"))));
        // SAFETY: the container is the view's own.
        if let Some(c) = unsafe { line.textContainer() } {
            c.setWidthTracksTextView(true);
            c.setLineFragmentPadding(0.0);
        }
        let scroll = NSScrollView::initWithFrame(NSScrollView::alloc(mtm), nothing);
        scroll.setDrawsBackground(false);
        scroll.setHasVerticalScroller(true);
        scroll.setAutohidesScrollers(true);
        scroll.setDocumentView(Some(&line));
        root.addSubview(&scroll);

        let bars = NSImageView::initWithFrame(NSImageView::alloc(mtm), rect(0.0, 0.0, BARS.0, BARS.1));
        bars.setAccessibilityElement(false);
        root.addSubview(&bars);

        let clear = NSColor::colorWithSRGBRed_green_blue_alpha(1.0, 1.0, 1.0, 0.12);
        let [r, g, b] = logo::ORANGE.map(|v| v as f64 / 255.0);
        let orange = NSColor::colorWithSRGBRed_green_blue_alpha(r, g, b, 1.0);
        let grey = NSColor::colorWithSRGBRed_green_blue_alpha(0.22, 0.22, 0.24, 1.0);
        let mic = knob(mtm, &root, ("mic.fill", 14.0), KNOB, (&clear, &white), tr!("Speak"), sel!(talk:));
        let send = knob(mtm, &root, ("arrow.up", 14.0), KNOB, (&orange, &white), tr!("Send  ↩"), sel!(send:));
        let stop = knob(mtm, &root, ("stop.fill", 13.0), KNOB, (&white, &NSColor::blackColor()), tr!("That is all, carry it out"), sel!(hush:));
        let cross = knob(mtm, &root, ("xmark", 9.0), CROSS, (&grey, &white), tr!("Fold up  Esc"), sel!(fold:));

        let now = Instant::now();
        let area = screen_of(mtm, NSEvent::mouseLocation()).unwrap_or(Area { x: 0.0, y: 0.0, w: 1440.0, h: 900.0 });
        let home = Home::load();
        let mut pet = Pet {
            window, root, glass, shade, face, scroll, line, hint, words, bars, mic, send, stop, cross,
            stays: false,
            read: None,
            on: false,
            home,
            guest: false,
            covered: false,
            from: None,
            tucked: 1.0,
            door: home.middle(area),
            called: None,
            area,
            looked: None,
            other: None,
            at: home.middle(area),
            base: home.middle(area),
            gone: 0.0,
            shows: true,
            warm: 0.0,
            side: (true, true),
            held: None,
            speed: (0.0, 0.0),
            touched: None,
            form: REST,
            look: (Dots::Ready, now),
            text: (String::new(), now),
            told: None,
            reading: Reading::default(),
            turn: Turn::default(),
            level: 0.0,
            flow: Flow::of(Dots::Ready, 0.0, 0.0, 0.0),
            born: now,
            ticked: now,
            faced: None,
            drawn: None,
            pointer: (NSEvent::mouseLocation(), now),
            opened: now,
        };
        pet.lay_out();
        pet
    }

    /// What the ear says now: the words it heard, or (true) why there are none.
    pub fn told(&mut self, says: Option<(bool, String)>) {
        self.told = says;
    }

    fn text(&self) -> String {
        self.line.string().to_string()
    }

    /// How tall the line's text is.
    fn tall(&self) -> f64 {
        // SAFETY: the view's own parts, on the main thread.
        let used = unsafe {
            match (self.line.layoutManager(), self.line.textContainer()) {
                (Some(m), Some(c)) => {
                    m.ensureLayoutForTextContainer(&c);
                    m.usedRectForTextContainer(&c).size.height
                }
                _ => 0.0,
            }
        };
        used.clamp(18.0, TALL).ceil()
    }

    /// The setting about recordings has changed.
    pub fn share(&self) {
        mac::share(&self.window);
    }

    fn unfold(&mut self) {
        if !OPEN.swap(true, Ordering::Relaxed) {
            self.opened = Instant::now();
        }
        self.window.makeKeyAndOrderFront(None);
        self.window.makeFirstResponder(Some(&self.line));
    }

    /// The keyboard goes back to the program in front: it was never made inactive.
    fn fold(&mut self) {
        self.called = None;
        if OPEN.swap(false, Ordering::Relaxed) {
            self.window.orderOut(None);
            self.window.orderFrontRegardless();
            self.give_back();
        }
    }

    /// The panel made our process the active one: this is the one it came from.
    pub fn came_from(&mut self, app: Option<Retained<NSRunningApplication>>) {
        self.from = app;
    }

    fn give_back(&mut self) {
        let active = NSApplication::sharedApplication(self.window.mtm()).isActive();
        if let Some(a) = self.from.take().filter(|_| active) {
            a.activateWithOptions(NSApplicationActivationOptions::empty());
        }
    }

    /// A bubble with its face in it is open: it is there, and not here as well.
    pub fn covered(&mut self, covered: bool) {
        self.covered = covered;
    }

    /// Where the words to the person come out: at the plate, if it is on the screen, else where
    /// the agent's cursor or the pointer is. Desktop points from the top left.
    pub fn place(&self, mtm: MainThreadMarker) -> Rect {
        let top = NSScreen::screens(mtm).iter().next().map_or(0.0, |s| s.frame().size.height);
        if self.stays {
            let Form { w, h, .. } = REST;
            let (x, y) = plate_at(self.base, (w, h), self.side, self.area);
            return Rect::new(x, top - y - h, x + w, top - y);
        }
        let (x, y) = hand::work().at.unwrap_or_else(|| {
            let p = NSEvent::mouseLocation();
            (p.x, top - p.y)
        });
        Rect::new(x - 8.0, y - 8.0, x + 8.0, y + 8.0)
    }

    /// Reads the settings now and then.
    fn look_up(&mut self) {
        if self.read.is_some_and(|t| t.elapsed() < Duration::from_secs(1)) {
            return;
        }
        if self.read.replace(Instant::now()).is_none() {
            keys::summon_by_keys(true);
        }
        let prefs = crate::engine::prefs::EnginePrefs::load();
        self.stays = prefs.face_stays();
        self.shows = prefs.overlay;
        if self.held.is_none() {
            // it may have been sent elsewhere from the settings
            self.home = Home::load();
        }
    }

    /// Whether it lives on the screen from now on.
    fn stay(&mut self, stays: bool) {
        if self.stays != stays {
            self.stays = stays;
            let mut prefs = crate::engine::prefs::EnginePrefs::load();
            prefs.face = Some(stays);
            if let Err(e) = prefs.save() {
                eprintln!("pet: {}", e);
            }
        }
    }

    /// Where it is between its place and its den, what part of its size it has and how solid it is.
    fn way(&self) -> ((f64, f64), f64, f64) {
        let (p, a, s) = hand::on_the_way(self.base, self.door, self.tucked);
        // on the panel it is as large as on the screen
        let a = if hand::den().panel.is_some() { 1.0 } else { a };
        (p, a, s * (1.0 - self.gone))
    }

    /// The part of the screen it may be on: on its way into the menu bar that too.
    fn room(&self) -> Area {
        Area { h: self.area.h + 60.0 * self.tucked, ..self.area }
    }

    /// One turn of the main loop.
    pub fn tell(&mut self, mtm: MainThreadMarker, now: Now) -> Option<Wish> {
        self.look_up();
        let call = hand::called();
        let keyed = keys::summoned();
        if call.is_some() || keyed {
            self.guest = true;
        }
        let covered = self.covered && !OPEN.load(Ordering::Relaxed);
        HERE.store((self.stays || self.guest) && !covered, Ordering::Relaxed);
        GUEST.store(self.guest, Ordering::Relaxed);
        let on = self.stays || self.guest || self.tucked < 1.0;
        if on != self.on {
            self.on = on;
            self.ticked = Instant::now();
            if on {
                self.window.setAlphaValue(0.0);
                self.window.orderFrontRegardless();
            } else {
                self.window.orderOut(None);
            }
        }
        if !on {
            self.gone = 0.0;
            return None;
        }
        let dt = self.ticked.elapsed().as_secs_f64().min(0.1);
        self.ticked = Instant::now();
        let mut work = hand::work();
        let voice = VOICE.load(Ordering::Relaxed) || now.look == Dots::Listening;
        work.out &= self.shows;
        // a question is for the person to answer, here as well: the agent touches nothing then
        let works = work.busy && !work.asks;
        let look = hand::look(now.look, voice, self.told.as_ref().is_some_and(|(bad, _)| *bad), &work);
        if self.look.0 != look {
            self.look = (look, Instant::now());
        }
        if self.text.0 != now.text {
            self.text = (now.text.to_string(), Instant::now());
        }
        let by_button = self.turn.by_button(voice);
        let hears = now.look == Dots::Listening;
        // a word to it brings it back from the work for that long
        let out = covered || (work.out && !voice);
        let before = self.text();
        if let Some(said) = hand::said(&before) {
            let end = NSRange::new(before.encode_utf16().count(), 0);
            // SAFETY: the range is the end of the text.
            unsafe { self.line.insertText_replacementRange(&NSString::from_str(&said), end) };
        }

        let mut wish = None;
        match call {
            Some(Call::Line(typed)) if !works => {
                // under the icon, where the panel was
                let d = hand::den().icon;
                let p = NSPoint::new(d.0 + d.2 / 2.0, d.1);
                self.area = screen_of(mtm, p).unwrap_or(self.area);
                self.called = Some((p.x, self.area.y + self.area.h - SIZE / 2.0 - 10.0));
                self.unfold();
                if !typed.is_empty() {
                    let end = NSRange::new(self.text().encode_utf16().count(), 0);
                    // SAFETY: the range is the end of the text.
                    unsafe { self.line.insertText_replacementRange(&NSString::from_str(&typed), end) };
                }
            }
            Some(Call::Held) => {
                let p = NSEvent::mouseLocation();
                self.area = screen_of(mtm, p).unwrap_or(self.area);
                (self.tucked, self.base) = (0.0, (p.x, p.y));
                self.held = Some(((0.0, 0.0), p, true));
            }
            _ => {}
        }
        if keyed && !works {
            if OPEN.load(Ordering::Relaxed) {
                self.fold();
            } else {
                let p = NSEvent::mouseLocation();
                self.area = screen_of(mtm, p).unwrap_or(self.area);
                self.called = Some((p.x, p.y));
                self.unfold();
                // ⌥ alone began to record before the rest of the keys came. A phrase already
                // being recognized is the person's, and it goes on
                if hand::RECORDING.load(Ordering::Relaxed) {
                    wish = Some(Wish::Forget);
                }
            }
        }
        match PRESSED.swap(0, Ordering::Relaxed) {
            SEND => {
                let text = self.text().trim().to_string();
                if !text.is_empty() {
                    self.line.setString(&NSString::from_str(""));
                    self.fold();
                    wish = Some(Wish::Say(text));
                }
            }
            FOLD => self.fold(),
            TALK => {
                // with nothing typed it is a command of its own: the pill is enough
                if self.text().trim().is_empty() {
                    self.fold();
                }
                self.turn.press();
                wish = Some(Wish::Mic(true));
            }
            HUSH => wish = Some(Wish::Mic(false)),
            _ => {}
        }
        // the agent may type and click now: none of that is for the line
        if works {
            self.fold();
        }
        // the waves and the shadow are not it: clicks there are for the program behind
        let over = self.over(NSEvent::mouseLocation());
        self.touched = if over { self.touched.or(Some(Instant::now())) } else { None };
        // while the agent works a press may be its own: the person's hand rests on it first
        let rests = self.touched.is_some_and(|t| t.elapsed() > Duration::from_millis(250));
        let through = self.gone > 0.0 || self.tucked > 0.5 || !(self.held.is_some() || (over && (!works || rests)));
        if self.window.ignoresMouseEvents() != through {
            self.window.setIgnoresMouseEvents(through);
        }
        self.warm = go(self.warm, if through { 0.0 } else { 1.0 }, 1.0 - (-dt * 14.0).exp(), 0.02);
        let was = self.at;
        self.drag(through, works, dt);
        let empty = self.text().trim().is_empty();
        let open = OPEN.load(Ordering::Relaxed);
        DRAFT.store(!empty, Ordering::Relaxed);
        // a click elsewhere: what is typed stays in sight, an empty line has no use
        if open && empty && !self.window.isKeyWindow() && self.opened.elapsed() > Duration::from_millis(300) {
            self.fold();
        }
        // up quickly but not at a bound, down slowly
        let loud = now.level as f64;
        self.level = if loud > self.level { self.level + (loud - self.level) * (1.0 - (-dt * 30.0).exp()) } else { loud.max(self.level * 0.9) };
        let calm = NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion();
        let to = Flow::of(self.look.0, if calm { 100.0 } else { self.look.1.elapsed().as_secs_f32() }, self.level as f32, self.warm as f32);
        self.flow = self.flow.toward(to, 1.0 - (-dt * 14.0).exp() as f32);
        // what it was called for is over
        if self.guest && !OPEN.load(Ordering::Relaxed) && !voice && !by_button && wish.is_none() && self.held.is_none() && !self.turn.pending() && !self.reading.holds() {
            (self.guest, self.called) = (false, None);
        }
        self.settle(mtm, &work, (open, hears, by_button), out, dt, was);
        self.enliven(hears);
        wish
    }

    /// Whether `p` is on the plate or the face, or on the cross at the plate's corner.
    fn over(&self, p: NSPoint) -> bool {
        let Form { w, h, line, .. } = self.form;
        let (x, y) = plate_at(self.at, (w, h), self.side, self.room());
        let out = if line > 0.0 { 6.0 } else { 0.0 };
        within(rect(x - out, y, w + out, h + out), p)
    }

    /// Follows the mouse that holds it; a click without a move unfolds the line.
    fn drag(&mut self, through: bool, works: bool, dt: f64) {
        let p = NSEvent::mouseLocation();
        if GRABBED.swap(false, Ordering::Relaxed) && !through {
            self.held = Some(((self.at.0 - p.x, self.at.1 - p.y), p, false));
            self.speed = (0.0, 0.0);
        }
        let Some((from, start, moved)) = self.held else { return };
        let moved = moved || (p.x - start.x).hypot(p.y - start.y) > 4.0;
        let hand_at = (p.x + from.0, p.y + from.1);
        let over = moved && hand::den().takes((p.x, p.y));
        hand::set_den(|d| d.over = over);
        if NSEvent::pressedMouseButtons() & 1 != 0 {
            self.held = Some((from, start, moved));
            if moved {
                // near a place it already sticks to it, so letting go changes nothing
                let to = if over { self.door } else { hand::near(hand_at, self.area).middle(self.area) };
                let before = self.base;
                // a little behind the hand, so that it glides into a place instead of jumping
                let k = 1.0 - (-dt * 34.0).exp();
                self.base = (go(before.0, to.0, k, 0.1), go(before.1, to.1, k, 0.1));
                if dt > 0.0 {
                    let now = ((self.base.0 - before.0) / dt, (self.base.1 - before.1) / dt);
                    self.speed = (self.speed.0 * 0.6 + now.0 * 0.4, self.speed.1 * 0.6 + now.1 * 0.4);
                }
            }
            return;
        }
        self.held = None;
        hand::set_den(|d| d.over = false);
        if !moved {
            let on_face = (start.x - self.at.0).hypot(start.y - self.at.1) <= SMALL / 2.0;
            if !on_face && !OPEN.load(Ordering::Relaxed) && self.reading.click() {
                return;
            }
            if !works {
                self.unfold();
            }
            return;
        }
        self.called = None;
        if over {
            self.fold();
            self.give_back();
            return self.stay(false);
        }
        // it stays where it was put, also on the other screens
        self.home = hand::near(hand::thrown(hand_at, self.speed), self.area);
        if let Err(e) = self.home.keep() {
            eprintln!("pet: {}", e);
        }
        self.stay(true);
        if !OPEN.load(Ordering::Relaxed) {
            self.give_back();
        }
    }

    /// Moves and grows a step towards what it has to be now.
    fn settle(&mut self, mtm: MainThreadMarker, work: &Work, (open, hears, by_button): (bool, bool, bool), out: bool, dt: f64, was: (f64, f64)) {
        let p = NSEvent::mouseLocation();
        if p != self.pointer.0 {
            self.pointer = (p, Instant::now());
        }
        let dragged = self.held.is_some_and(|(_, _, moved)| moved);
        if self.looked.is_none_or(|t| t.elapsed() > Duration::from_millis(200)) {
            self.looked = Some(Instant::now());
            if let Some(a) = screen_of(mtm, p) {
                // passing through another screen is not yet working there
                if a == self.area || dragged {
                    (self.area, self.other) = (a, None);
                } else if !open && self.other.get_or_insert_with(Instant::now).elapsed() > Duration::from_millis(400) {
                    (self.area, self.other) = (a, None);
                }
            }
        }
        let told = self.told.as_ref().or(work.end.as_ref()).map(|(_, t)| t.as_str());
        let news = matches!(self.look.0, Dots::Thinking | Dots::Problem) && !work.busy && self.text.1.elapsed() < TOLD;
        let says = if work.asks && !hears {
            Some(tr!("Waiting for your answer"))
        } else if hears {
            // the waves say it when the key is held; what the button began needs a button to end it
            by_button.then(|| tr!("Listening"))
        } else {
            told.or(news.then_some(self.text.0.as_str()))
        };
        let says = says.map(|s| s.replace(['\r', '\n'], " "));
        let elsewhere = open || hears || out || work.asks || dragged;
        let over = self.touched.is_some();
        let words = &self.words;
        let says = self.reading.says(says.as_deref(), |s| wide(words, s) > WORDS, over, elsewhere);
        let to = match &says {
            _ if open => Form::open(self.tall()),
            Some(says) => {
                let own = wide(&self.words, says);
                if self.reading.whole() {
                    self.words.setLineBreakMode(NSLineBreakMode::ByWordWrapping);
                    let w = own.min(READ_WIDE);
                    let tall = self.words.cell().map_or(18.0, |c| c.cellSizeForBounds(rect(0.0, 0.0, w, 10_000.0)).height);
                    Form::whole(w, tall.ceil().min(READ_TALL))
                } else {
                    self.words.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
                    Form::pill(own, hears)
                }
            }
            None => REST,
        };
        let calm = NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion();
        let step = |rate: f64| if calm { 1.0 } else { 1.0 - (-dt * rate).exp() };
        let before = (self.form, was, self.side, self.gone, self.tucked);
        let den = hand::den();
        if let Some(d) = den.door() {
            self.door = d;
        }
        // with the panel open it looks out of there
        let inside = !dragged && !open && !(out && self.gone > 0.0) && (den.panel.is_some() || !(self.stays || self.guest));
        self.tucked = hand::fly(self.tucked, inside, dt, calm);
        if self.gone == 1.0 && out && !self.stays && !self.guest {
            // it is the cursor now, and the engine shows that
            self.tucked = 1.0;
        }
        hand::set_den(|d| d.inside = self.tucked);
        self.form = self.form.toward(to, step(18.0));
        self.gone = hand::fly(self.gone, out, dt, calm);
        if !dragged {
            let home = self.called.unwrap_or_else(|| self.home.middle(self.area));
            // out of sight it has no way to go
            let k = if self.tucked == 1.0 { 1.0 } else { step(13.0) };
            self.base = (go(self.base.0, home.0, k, 0.5), go(self.base.1, home.1, k, 0.5));
            if self.form.w < REST.w + 2.0 {
                self.side = hand::sides(home, self.area);
            }
        }
        // out of sight there is nothing to move
        if self.gone < 1.0 {
            self.at = self.way().0;
        }
        let quiet = !open && says.is_none() && self.look.0 == Dots::Ready && self.held.is_none();
        let idle = quiet && self.pointer.1.elapsed() > AWAY;
        let alpha = self.window.alphaValue();
        let want = if idle { 0.0 } else { self.way().2 };
        if alpha != want {
            let next = alpha + (want - alpha) * step(if idle { 4.0 } else { 18.0 });
            self.window.setAlphaValue(if (want - next).abs() < 0.02 { want } else { next });
        }
        if before != (self.form, self.at, self.side, self.gone, self.tucked) || open || hears {
            self.lay_out();
        }
        let folded = self.form.line < 0.02;
        let plain = !hears || !(by_button || open);
        hide(&self.stop, plain);
        hide(&self.bars, !hears);
        hide(&self.mic, hears || (folded && self.form.pill > 0.98));
        hide(&self.send, folded);
    }

    /// Puts everything in its place for the present form.
    fn lay_out(&mut self) {
        let Form { w, h, line, pill } = self.form;
        let (x, y) = plate_at(self.at, (w, h), self.side, self.room());
        let frame = rect((x - MARGIN).round(), (y - MARGIN).round(), (w + 2.0 * MARGIN).round(), (h + 2.0 * MARGIN).round());
        if self.window.frame() != frame {
            self.window.setFrame_display(frame, false);
        }
        self.root.setFrameSize(frame.size);
        // only the face flies into the menu bar
        let solid = (1.0 - 2.0 * self.tucked).max(0.0);
        let plate = solid == 1.0;
        if self.window.hasShadow() != plate {
            self.window.setHasShadow(plate);
        }
        let round = SIZE / 2.0 + (ROUND - SIZE / 2.0) * line;
        for v in [&**self.glass, &*self.shade] {
            v.setFrame(rect(MARGIN, MARGIN, w, h));
            v.setAlphaValue(solid);
            if let Some(l) = v.layer() {
                l.setCornerRadius(round);
            }
        }
        // the picture has room for the waves round the face
        let small = SMALL * self.way().1;
        let out = (SMALL - small) / 2.0 - figure::PAD * small / SIZE;
        let whole = small * figure::SIDE / SIZE;
        self.face.setFrame(rect(MARGIN + INSET + out, MARGIN + h - INSET - SMALL + out, whole, whole));

        let left = MARGIN + INSET + SMALL + 12.0;
        let right = MARGIN + w - 10.0;
        let knobs = MARGIN + (SIZE - KNOB) / 2.0;
        let hears = self.look.0 == Dots::Listening;
        self.send.setFrameOrigin(NSPoint::new(right - KNOB, knobs));
        let empty = self.text().trim().is_empty();
        self.send.setAlphaValue(line * if empty { 0.35 } else { 1.0 });
        // with the line the stop button takes the microphone's place
        let second = right - KNOB - (KNOB + 8.0) * line;
        self.mic.setFrameOrigin(NSPoint::new(second, knobs));
        self.mic.setAlphaValue(line.max(1.0 - pill) * solid);
        self.stop.setFrameOrigin(NSPoint::new(second, knobs));
        // with the key held they stand where the microphone was
        let bars = if pill + line < 0.02 { second + (KNOB - BARS.0) / 2.0 } else { second - 12.0 - BARS.0 };
        self.bars.setFrameOrigin(NSPoint::new(bars, MARGIN + (SIZE - BARS.1) / 2.0));

        let end = if hears { bars } else { second } - 12.0;
        let pad = (SIZE - 18.0) / 2.0;
        let column = rect(left, MARGIN + pad, (end - left).max(1.0), (h - 2.0 * pad).max(1.0));
        self.scroll.setFrame(column);
        self.scroll.setAlphaValue(line);
        self.scroll.setHidden(line < 0.02);
        self.hint.setFrame(rect(left - 2.0, MARGIN + pad - 1.0, column.size.width, 20.0));
        self.hint.setAlphaValue(line);
        self.hint.setHidden(line < 0.02 || !self.text().is_empty());
        let room = if hears { end } else { right } - left;
        self.words.setFrame(rect(left - 4.0, MARGIN + pad, (room + 4.0).max(1.0), (h - 2.0 * pad).max(1.0)));
        self.words.setAlphaValue(pill);
        self.words.setHidden(pill < 0.02 || line > 0.5);
        self.cross.setFrameOrigin(NSPoint::new(MARGIN - 6.0, MARGIN + h - CROSS + 6.0));
        self.cross.setAlphaValue(line);
        self.cross.setHidden(line < 0.02);
    }

    /// The next picture of the face and of the loudness.
    fn enliven(&mut self, hears: bool) {
        if self.faced.is_some_and(|t| t.elapsed() < STEP) || self.window.alphaValue() == 0.0 {
            return;
        }
        self.faced = Some(Instant::now());
        let t = self.born.elapsed().as_secs_f32();
        if hears {
            self.bars.setImage(bars(self.level, t as f64).as_deref());
        }
        let calm = NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion();
        let pose = if calm {
            face::STILL
        } else {
            let p = NSEvent::mouseLocation();
            let gaze = (face::MIDDLE.0 + 2.0 * (p.x - self.at.0) as f32, face::MIDDLE.1 - 2.0 * (p.y - self.at.1) as f32);
            let mut pose = face::pose(t, self.look.0, self.level as f32, Some(gaze));
            if self.held.is_some_and(|(_, _, moved)| moved) {
                // lifted off the ground: it looks ahead with wide eyes
                (pose.big, pose.look) = (1.25, (0.0, 0.0));
            }
            pose
        };
        let figure = Figure { t: if calm { 0.0 } else { t }, since: if calm { 100.0 } else { self.look.1.elapsed().as_secs_f32() }, pose, ..self.figure() };
        self.draw(figure.rounded());
    }

    fn figure(&self) -> Figure {
        Figure { look: self.look.0, since: 100.0, t: 0.4, flow: self.flow, pose: face::STILL, room: 0.2 }
    }

    fn draw(&mut self, f: Figure) {
        if self.drawn != Some(f) {
            let scale = self.window.backingScaleFactor().max(1.0) as f32;
            self.face.setImage(mac::square(figure::render(&f, scale), figure::SIDE).as_deref());
            self.drawn = Some(f);
        }
    }

    /// For the pictures: how it looks with `text` in the open line, or folded up.
    pub fn sample(mtm: MainThreadMarker, look: Dots, says: &str, text: Option<&str>, button: bool, whole: bool) -> Retained<NSView> {
        let mut pet = Pet::new(mtm);
        pet.look = (look, Instant::now());
        pet.text = (says.to_string(), Instant::now());
        pet.level = 0.8;
        (pet.stays, pet.tucked) = (true, 0.0);
        pet.flow = Flow::of(look, 0.4, 0.8, 0.0);
        pet.area = Area { x: 0.0, y: 0.0, w: 1440.0, h: 900.0 };
        pet.form.w = if text.is_some() { WIDE } else { REST.w };
        pet.lay_out();
        pet.line.setString(&NSString::from_str(text.unwrap_or_default()));
        // as long as any way to a new form takes
        for k in 0..120 {
            if whole && k == 60 {
                pet.reading.click();
            }
            pet.settle(mtm, &Work::default(), (text.is_some(), look == Dots::Listening, button), false, 0.1, pet.at);
        }
        pet.bars.setImage(bars(0.8, 0.4).as_deref());
        pet.draw(pet.figure());
        pet.window.setContentView(None);
        pet.root.clone().into_super()
    }
}

/// Told again what it knows, AppKit would still draw the window anew.
fn wide(words: &NSTextField, says: &str) -> f64 {
    let says = NSString::from_str(says);
    if !words.stringValue().isEqualToString(&says) {
        words.setStringValue(&says);
    }
    words.cell().map_or(0.0, |c| c.cellSizeForBounds(rect(0.0, 0.0, 100_000.0, 100.0)).width.ceil())
}

fn hide(v: &NSView, hidden: bool) {
    if v.isHidden() != hidden {
        v.setHidden(hidden);
    }
}

/// What of the screen with `p` on it windows may use.
fn screen_of(mtm: MainThreadMarker, p: NSPoint) -> Option<Area> {
    let r = NSScreen::screens(mtm).iter().find(|s| within(s.frame(), p))?.visibleFrame();
    Some(Area { x: r.origin.x, y: r.origin.y, w: r.size.width, h: r.size.height })
}
