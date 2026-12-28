//! The first set-up: a card in the middle of the window, one thing at a time. First Figaro at
//! work, drawn in dots; then plain steps, each with one drawing or one list, a title, a line
//! and one main button: the AI (only while none that works was chosen), what macOS has to
//! allow, the key to press, how to stop, and where Figaro is. What is done is kept at once,
//! the step too, so a reopened program goes on where it was left, checked against what is
//! really there.
use super::art::{self, Icon};
#[cfg(any(target_os = "macos", target_os = "windows"))]
use super::fetch::Fetch;
use super::kit;
use super::look::*;
use super::providers::{self, Standing, THINKERS};
use crate::brain::Thinker;
use crate::holdkey::{self, Capture, HoldKey};
use crate::setup::{Setup, Stage as Step};
use crate::{tr, trf};
use eframe::egui::{self, pos2, vec2, Align2, Color32, CornerRadius, Pos2, Rect, Stroke, StrokeKind, Ui};
use std::time::Duration;
#[cfg(target_os = "macos")]
use std::time::Instant;

mod dots;
mod plain;

/// The card at its largest; the smallest window has room for 720 by 450.
const CARD: egui::Vec2 = vec2(720.0, 560.0);
/// Over the card: the window's own buttons, the language and the cross.
const TOP: f32 = 54.0;
const ROUND: u8 = 22;
const PAD_CARD: f32 = 20.0;
const BUTTON_H: f32 = 36.0;
/// What is left for the words and the buttons under a drawing.
const UNDER: f32 = 168.0;
const ROW_H: f32 = 50.0;
const LIST_W: f32 = 520.0;

/// Figaro's own orange, for the buttons here, and brighter for words on a dark card.
const ACCENT: Color32 = Color32::from_rgb(0xc9, 0x48, 0x0f);
const BRIGHT: Color32 = Color32::from_rgb(0xff, 0x8a, 0x52);

/// What there is on this computer to turn speech into text.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
enum Hears {
    Works,
    /// A speech model can be downloaded.
    NoModel,
    /// Nothing can: the set-up does not speak of the voice.
    Never,
}

/// The steps, in order. The AI's only when it is asked for.
fn steps(brain: bool, mac: bool) -> Vec<Step> {
    let all = [Step::Hello, Step::Brain, Step::Access, Step::Key, Step::Stop, Step::Ready];
    all.into_iter().filter(|s| (brain || *s != Step::Brain) && (mac || *s != Step::Access)).collect()
}

/// What macOS has to allow, in the order it is asked for.
#[cfg(target_os = "macos")]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Need {
    Microphone,
    Speech,
    Accessibility,
    Screen,
}

/// What is still in the way of the first command; the same for a voice and for text.
#[derive(Clone, Debug, PartialEq)]
enum Lack {
    /// The AI chosen does not work, and why.
    Brain(Thinker, Standing),
    #[cfg(target_os = "macos")]
    Model,
    #[cfg(target_os = "macos")]
    Downloading,
    #[cfg(target_os = "macos")]
    Access(Vec<Need>),
    #[cfg(target_os = "macos")]
    Restart,
}

/// What a step says and offers.
#[derive(Default)]
struct Scene {
    title: String,
    /// The part of the title in Figaro's colour: a key.
    key: String,
    text: String,
    /// The main button when it does something of its own, and whether it can be pressed.
    act: Option<(String, bool)>,
    /// A quiet way of its own.
    link: Option<String>,
    /// Nothing is left to do here.
    done: bool,
    warn: Option<String>,
    /// How the first command went.
    hint: Option<String>,
}

pub struct Guide {
    step: Step,
    voice: bool,
    /// What is said and drawn is for a Mac; the other way round only in a picture.
    mac: bool,
    hears: Hears,
    /// What is held to speak.
    talk: HoldKey,
    /// Listens for the keys on their step.
    capture: Capture,
    /// Why the keys pressed last cannot be held to speak.
    refused: Option<&'static str>,
    /// The keys were pressed on their step.
    passed: bool,
    /// Whether the step of the AI is among the steps: None until it is known.
    ask_brain: Option<bool>,
    /// Not yet put on the first step that is not finished.
    resume: bool,
    #[cfg(target_os = "macos")]
    key: crate::ear::EarKey,
    #[cfg(target_os = "macos")]
    saved_key: crate::ear::EarKey,
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    pub fetch: Option<Fetch>,
    #[cfg(target_os = "macos")]
    rivals: (Option<Instant>, Vec<String>, bool),
    #[cfg(target_os = "macos")]
    needs: crate::home::Needs,
    /// Esc was pressed on its step, and how long the pointer had worked by then.
    stopped: Option<f32>,
    /// The person asked the system for less motion.
    calm: bool,
    show: dots::Show,
    /// The last thing the pilot said before the first command, to tell a new one from it.
    before: Option<Option<(String, String)>>,
    /// The voice or the typing was turned on for the first command.
    started: bool,
    /// Chosen by the person: a better find does not change it.
    chosen: bool,
    error: Option<String>,
    sample: bool,
}

impl Guide {
    pub fn new() -> Guide {
        #[cfg(target_os = "macos")]
        let key = {
            crate::ear::use_ear_folder();
            crate::ear::load_key()
        };
        let setup = Setup::load();
        let chosen = setup.done || setup.brain;
        #[allow(unused_mut)]
        let mut g = Guide {
            // set up again from the settings: the first step not finished, looked for below
            step: if setup.done { Step::Ready } else { setup.stage },
            voice: setup.voice,
            mac: cfg!(target_os = "macos"),
            hears: hears(),
            #[cfg(target_os = "macos")]
            talk: key.key,
            #[cfg(target_os = "windows")]
            talk: crate::ear::load_key(),
            #[cfg(not(any(target_os = "macos", target_os = "windows")))]
            talk: HoldKey::RIGHT_ALT,
            capture: Default::default(),
            refused: None,
            passed: false,
            ask_brain: (!chosen).then_some(true),
            resume: true,
            #[cfg(target_os = "macos")]
            saved_key: key.clone(),
            #[cfg(target_os = "macos")]
            key,
            #[cfg(any(target_os = "macos", target_os = "windows"))]
            fetch: None,
            #[cfg(target_os = "macos")]
            rivals: (None, Vec::new(), false),
            #[cfg(target_os = "macos")]
            needs: Default::default(),
            stopped: None,
            calm: dots::calm(),
            show: dots::Show::new(dots::calm()),
            before: None,
            started: false,
            chosen,
            error: None,
            sample: false,
        };
        #[cfg(target_os = "macos")]
        g.settle_engine();
        g
    }

    /// A step for a picture, nothing of this computer in it.
    /// “-windows” at the end: as it is on Windows, “-windows-voice”: with speech recognized there,
    /// “-windows-model”: once a model is downloaded.
    pub fn demo(step: &str) -> Option<Guide> {
        let (step, windows) = match step.split_once("-windows") {
            Some((step, rest)) => (step, Some(match rest {
                "-voice" => Hears::Works,
                "-model" => Hears::NoModel,
                _ => Hears::Never,
            })),
            None => (step, None),
        };
        let at = match step {
            "hello" | "hello-face" => Step::Hello,
            "brain" | "brain-sign-in" | "brain-no-model" | "brain-unchosen" => Step::Brain,
            #[cfg(target_os = "macos")]
            "access" | "access-done" | "access-text" => Step::Access,
            "key" | "key-held" | "key-done" | "key-refused" | "key-text" => Step::Key,
            "stop" | "stop-done" => Step::Stop,
            "ready" | "ready-text" | "ready-done" => Step::Ready,
            #[cfg(target_os = "macos")]
            "ready-load" | "ready-almost" => Step::Ready,
            _ => return None,
        };
        let mut g = Guide::new();
        (g.step, g.voice, g.chosen, g.sample, g.ask_brain, g.resume, g.calm) = (at, !step.ends_with("-text"), step != "brain-unchosen", true, Some(true), false, true);
        (g.mac, g.hears, g.talk) = (true, Hears::Works, HoldKey { side: crate::holdkey::Side::Left, ..HoldKey::RIGHT_ALT });
        if let Some(hears) = windows {
            (g.mac, g.hears, g.talk) = (false, hears, HoldKey::RIGHT_ALT);
        }
        g.show = dots::Show::new(true);
        g.show.face = step == "hello-face";
        let codes = |names: [&str; 2]| names.into_iter().filter_map(crate::keys::keycode).collect::<Vec<_>>();
        if step == "key-held" {
            g.capture = Capture::demo(&codes(["ctrl", "shift"]));
        }
        g.refused = (step == "key-refused").then(|| HoldKey::pressed(&codes(["shift", "a"]), !g.mac).err()).flatten();
        if step == "key-done" {
            g.passed = true;
            g.talk = HoldKey::pressed(&codes(["ctrl", "shift"]), !g.mac).unwrap_or(g.talk);
        }
        g.stopped = (step == "stop-done").then_some(0.0);
        #[cfg(target_os = "macos")]
        {
            use dictation::settings::EngineChoice;
            g.key = crate::ear::EarKey { key: g.talk, mode: dictation::gesture::Mode::default(), engine: EngineChoice::Apple, model: "turbo".into(), language: Some("ru-RU".into()), words: String::new() };
            g.saved_key = g.key.clone();
            if step == "ready-load" {
                g.key.engine = EngineChoice::Whisper;
                g.fetch = Some(Fetch::demo(0.43));
            }
            let all = at != Step::Access || step == "access-done";
            g.needs = crate::home::Needs { accessibility: all, screen: all, microphone: true, speech: all, planner: true };
            if step == "ready-almost" {
                (g.needs.accessibility, g.needs.screen) = (false, false);
            }
        }
        if step == "ready-done" {
            g.before = Some(None);
        }
        Some(g)
    }

    /// Draws the step. True: the set-up is over.
    pub fn show(&mut self, ui: &mut Ui, area: Rect, brains: &mut providers::Page, #[cfg(target_os = "macos")] live: &crate::home::Shared, look: &Look) -> bool {
        brains.look(ui.ctx());
        #[cfg(target_os = "macos")]
        if !self.sample {
            self.needs = live.lock().unwrap().needs;
        }
        self.decide(brains);
        self.tick(ui, brains);
        let steps = steps(self.ask_brain.unwrap_or(true), self.mac);
        let at = steps.iter().position(|s| *s == self.step).unwrap_or(0);
        let mut over = false;

        // the buttons here are in Figaro's own colour
        let look = &Look { accent: ACCENT, ..*look };
        let room = Rect::from_min_max(pos2(area.left(), area.top() + TOP), area.max - vec2(0.0, 16.0));
        let plate = Rect::from_center_size(room.center(), vec2(CARD.x.min(room.width() - 32.0), CARD.y.min(room.height())));
        ui.painter().rect(plate, ROUND, look.card, Stroke::new(1.0, look.border), StrokeKind::Inside);
        // a new step comes up from nothing
        let seen = ui.ctx().animate_bool_with_time(ui.scope_id().with(("step", at)), true, if self.calm { 0.0 } else { 0.25 });
        let mut body = ui.new_child(egui::UiBuilder::new().id_salt(("guide", at)).max_rect(plate));
        if !self.sample {
            body.set_opacity(seen);
        }
        let inner = plate.shrink(PAD_CARD);
        let scene = self.scene(brains);
        let p = body.painter().clone();
        let (mid, wide) = (inner.center().x, inner.width() - 16.0);

        let rows = self.rows();
        let mut y = if rows > 0 {
            let high = 60.0 + rows as f32 * (ROW_H + 8.0) + if scene.link.is_some() { 32.0 } else { 0.0 };
            inner.top() + ((inner.height() - BUTTON_H - high) / 2.0).max(8.0)
        } else {
            let field = Rect::from_min_max(plate.min, pos2(plate.right(), plate.bottom() - UNDER));
            self.art(&body, field, look);
            field.bottom() + 32.0
        };
        titled(&p, pos2(mid, y), &scene.title, &scene.key, look, wide);
        y += 18.0;
        y += words(&p, pos2(mid, y), &scene.text, reg(BODY), look.gray, wide);
        if rows > 0 {
            y += 16.0;
            y += self.list(&mut body, pos2(mid, y), brains, look);
        }
        // painted words are not seen by VoiceOver: the card says them as one label
        let said = [scene.title.as_str(), scene.text.as_str(), scene.hint.as_deref().unwrap_or(""), self.error.as_deref().or(scene.warn.as_deref()).unwrap_or("")].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ");
        let card = body.interact(Rect::from_min_size(inner.min, vec2(inner.width(), 1.0)), body.scope_id().with("said"), egui::Sense::hover());
        card.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &said));
        if let Some(h) = &scene.hint {
            y += 4.0;
            y += words(&p, pos2(mid, y), h, reg(NOTE), hot(look), wide);
        }
        if let Some(w) = self.error.as_ref().or(scene.warn.as_ref()) {
            y += 4.0;
            y += words(&p, pos2(mid, y), w, reg(NOTE), if self.error.is_some() { look.red } else { WARN }, wide);
        }
        let mut linked = false;
        if let Some(text) = &scene.link {
            let w = kit::width(&p, text, reg(BODY)) + 24.0;
            let r = Rect::from_center_size(pos2(mid, y + 18.0), vec2(w, 28.0));
            let b = kit::press(&body, r, body.scope_id().with("link"), text);
            kit::shade(&p, r, 14.0, &b, look);
            kit::line(&p, r.center(), Align2::CENTER_CENTER, text, reg(BODY), hot(look), w);
            linked = b.clicked();
        }

        // the foot: back, where one is, and on
        let foot = inner.bottom() - BUTTON_H;
        let width = |text: &str| (kit::width(&p, text, med(BODY)) + 40.0).max(110.0);
        let mut right = inner.right();
        let mut place = |w: f32| {
            right -= w + 8.0;
            Rect::from_min_size(pos2(right + 8.0, foot), vec2(w, BUTTON_H))
        };
        let last = at + 1 == steps.len();
        let mut act = false;
        let mut on = false;
        if let Some((text, can)) = &scene.act {
            #[allow(unused_mut)]
            let mut weight = kit::Weight::Main;
            #[cfg(target_os = "macos")]
            if let Some(f) = &self.fetch {
                weight = kit::Weight::Progress(f.part());
            }
            act = kit::button(&body, place(width(text)), text, weight, *can, look);
        }
        if scene.act.is_none() || self.step != Step::Hello {
            let word = if last && scene.done { tr!("Done") } else if scene.done { tr!("Next") } else { tr!("Later") };
            let r = place(if scene.done { width(word) } else { kit::width(&p, word, med(BODY)) + 32.0 });
            if scene.done {
                on = kit::button(&body, r, word, kit::Weight::Main, true, look);
            } else {
                let b = kit::press(&body, r, body.scope_id().with("later"), word);
                kit::shade(&p, r, BUTTON_H / 2.0, &b, look);
                kit::line(&p, r.center(), Align2::CENTER_CENTER, word, med(BODY), look.gray, r.width());
                on = b.clicked();
            }
        }
        let back = tr!("Back");
        if at > 0 && kit::button(&body, Rect::from_min_size(pos2(inner.left(), foot), vec2(width(back), BUTTON_H)), back, kit::Weight::Quiet, true, look) {
            self.go(steps[at - 1], brains);
        }
        let left = mid - 16.0 * (steps.len() as f32 - 1.0) / 2.0;
        for (n, s) in steps.iter().enumerate() {
            let c = pos2(left + n as f32 * 16.0, foot + BUTTON_H / 2.0);
            let name = trf!("Step {} of {}", n + 1, steps.len());
            let b = kit::press(&body, Rect::from_center_size(c, vec2(16.0, BUTTON_H)), body.scope_id().with(("dot", n)), &name);
            p.circle_filled(c, if n == at { 5.0 } else { 4.0 }, if n == at { dots::ORANGE } else { look.border });
            if b.clicked() && n != at {
                self.go(*s, brains);
            }
        }
        if on {
            if last {
                over = self.finish();
            } else {
                self.go(steps[at + 1], brains);
            }
        }

        if self.step == Step::Hello {
            self.language(ui, area, look);
        }

        // the whole thing can be left at once
        let c = pos2(area.right() - 28.0, area.top() + 28.0);
        let r = Rect::from_center_size(c, vec2(36.0, 36.0));
        let b = kit::press(ui, r, ui.scope_id().with("close"), tr!("Close the set-up"));
        ui.painter().circle(c, 18.0, look.card, Stroke::new(1.0, look.border));
        kit::shade(ui.painter(), r, 18.0, &b, look);
        art::icon(ui.painter(), Icon::Close, c, 18.0, look.text);
        over |= b.clicked() && self.finish();

        if act {
            self.act(ui, brains);
        }
        if linked {
            self.link(ui, brains);
        }
        over
    }

    /// How many rows the step's list has; none: it has a drawing.
    fn rows(&self) -> usize {
        match self.step {
            Step::Brain => THINKERS.len(),
            #[cfg(target_os = "macos")]
            Step::Access => self.needed().len(),
            _ => 0,
        }
    }

    /// Once it is known what is here: whether to ask about the AI, and which step to go on from.
    fn decide(&mut self, brains: &providers::Page) {
        if self.sample {
            return;
        }
        if self.ask_brain.is_none() {
            match brains.standing(brains.planner()).0 {
                Standing::Looking => return,
                Standing::Works => self.ask_brain = Some(false),
                _ => self.ask_brain = Some(true),
            }
        }
        if !self.resume {
            return;
        }
        self.resume = false;
        let steps = steps(self.ask_brain.unwrap_or(true), self.mac);
        if !steps.contains(&self.step) {
            self.step = Step::Hello;
        }
        // what was finished before may be undone since: access taken back, a model deleted
        if let Some(s) = steps.iter().skip(1).take_while(|s| **s < self.step).find(|s| !self.finished(**s, brains)) {
            self.step = *s;
        }
    }

    /// Nothing is left to do on this step.
    fn finished(&self, step: Step, brains: &providers::Page) -> bool {
        match step {
            Step::Brain => self.chosen && brains.standing(brains.planner()).0 == Standing::Works,
            #[cfg(target_os = "macos")]
            Step::Access => !self.lacks(brains).iter().any(|l| matches!(l, Lack::Access(_) | Lack::Restart)),
            _ => true,
        }
    }

    /// The keys that open the line to type in.
    fn line_keys(&self) -> Vec<u16> {
        [if self.mac { "shift" } else { "ctrl" }, "alt", "space"].into_iter().filter_map(crate::keys::keycode).collect()
    }

    /// The step of the keys: what is pressed together and let go is held to speak from now on.
    /// Who only types tries the keys of the line.
    fn listen(&mut self, ui: &Ui) {
        #[cfg(target_os = "windows")]
        crate::ear::choosing();
        let taken = self.capture.look(ui.input(|i| i.focused));
        if !self.capture.down().is_empty() {
            self.refused = None;
            self.passed &= !self.speaks();
        }
        let Some(codes) = taken else { return };
        if !self.speaks() {
            self.passed |= self.line_keys().iter().all(|c| codes.contains(c));
            return;
        }
        match HoldKey::pressed(&codes, !self.mac) {
            Ok(k) => {
                (self.talk, self.passed) = (k, true);
                #[cfg(target_os = "macos")]
                {
                    self.key.key = k;
                    self.rivals.0 = None;
                }
                self.error = self.keep(Setup::load().done).err();
            }
            Err(why) => self.refused = Some(why),
        }
    }

    /// What goes on by itself: finds, downloads and the keys.
    fn tick(&mut self, ui: &Ui, brains: &mut providers::Page) {
        if self.sample {
            return;
        }
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        {
            if let Some((r, _model)) = self.fetch.as_ref().and_then(|f| Some((f.over()?, f.model))) {
                self.fetch = None;
                #[cfg(target_os = "windows")]
                let r = r.map_err(|e| trf!("The model did not download: {}", e)).and_then(|_| crate::voice::choice::downloaded(_model));
                #[cfg(target_os = "macos")]
                let r = r.map_err(|e| trf!("The model did not download: {}", e));
                self.error = r.err();
                self.hears = hears();
            }
            if self.fetch.is_some() {
                ui.ctx().request_repaint_after(Duration::from_millis(100));
            }
            #[cfg(target_os = "macos")]
            if self.step == Step::Key && self.voice && self.rivals.0.is_none_or(|t| t.elapsed() > Duration::from_secs(3)) {
                self.rivals = (Some(Instant::now()), super::rivals::listening(), super::rivals::fn_taken());
            }
        }
        if self.step == Step::Key {
            self.listen(ui);
        }
        if self.step == Step::Stop && self.stopped.is_none() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.stopped = Some(self.worked(ui));
        }
        if self.step == Step::Ready && !self.started && self.lacks(brains).is_empty() {
            self.start();
        }
        let next = match self.step {
            Step::Key => 30,
            Step::Stop if self.stopped.is_none() && !self.calm => 33,
            // the show asks for its own frames
            Step::Brain | Step::Hello | Step::Stop => return,
            _ => 250,
        };
        ui.ctx().request_repaint_after(Duration::from_millis(next));
    }

    /// How long the pointer of the step “Esc” has been at work.
    fn worked(&self, ui: &Ui) -> f32 {
        if self.calm {
            return 0.0;
        }
        let now = ui.input(|i| i.time);
        let from = ui.ctx().data_mut(|d| *d.get_temp_mut_or_insert_with(egui::Id::unique("guide-worked"), || now));
        (now - from) as f32
    }

    /// What stands between the person and the first command. Nothing is switched for them:
    /// an AI chosen for its privacy stays chosen, it is only said what it still needs.
    fn lacks(&self, brains: &providers::Page) -> Vec<Lack> {
        let mut all = Vec::new();
        let who = brains.planner();
        let standing = if self.sample { Standing::Works } else { brains.standing(who).0 };
        if !self.chosen || !matches!(standing, Standing::Works | Standing::Looking) {
            all.push(Lack::Brain(who, standing));
        }
        #[cfg(target_os = "macos")]
        {
            if self.fetch.is_some() {
                all.push(Lack::Downloading);
            } else if self.voice && self.key.engine == dictation::settings::EngineChoice::Whisper && !self.sample && dictation::models::model(&self.key.model).installed().is_none() {
                all.push(Lack::Model);
            }
            let missing: Vec<Need> = self.needed().into_iter().filter(|n| !self.given(*n)).collect();
            if !missing.is_empty() {
                all.push(Lack::Access(missing));
            } else if self.restart_needed() {
                all.push(Lack::Restart);
            }
        }
        all
    }

    fn scene(&self, brains: &providers::Page) -> Scene {
        let mut s = Scene { done: true, ..Default::default() };
        let mut say = |title: &str, text: &str| (s.title, s.text) = (title.into(), text.into());
        match self.step {
            Step::Hello => {
                let both = self.mac || self.hears != Hears::Never;
                say(tr!("Meet Figaro"), if both { tr!("Say or write what to do, and it does it by itself.") } else { tr!("Write what to do, and it does it by itself.") });
                s.act = Some((tr!("Set up").into(), true));
            }
            Step::Brain => {
                say(tr!("Choose your AI"), tr!("It decides what to press. One is enough."));
                s.done = self.finished(Step::Brain, brains);
                s.warn = brains.wrong();
            }
            Step::Access => {
                #[cfg(target_os = "macos")]
                {
                    s.done = self.finished(Step::Access, brains);
                    if self.missing().is_none() && self.restart_needed() {
                        say(tr!("Restart Figaro to finish"), tr!("macOS lets Figaro see the screen only after a restart. It comes back to this step."));
                        s.act = Some((tr!("Restart Figaro").into(), true));
                    } else {
                        say(tr!("Let Figaro see and click"), if s.done { tr!("Everything is allowed") } else { tr!("macOS will ask about each of them.") });
                        if !s.done || !self.voice {
                            s.link = Some(if self.voice { tr!("I will only type").into() } else { tr!("I want to speak too").into() });
                        }
                    }
                }
            }
            Step::Key => {
                let down = !self.capture.down().is_empty();
                if self.speaks() {
                    // the one set now is as good: nobody has to choose
                    if down {
                        s.key = holdkey::words(self.capture.seen(), !self.mac);
                        (s.title, s.text) = (s.key.clone(), tr!("Let go, and you will speak with it.").into());
                    } else if self.passed {
                        s.key = self.calls();
                        (s.title, s.text) = self.calling(&s.key);
                        s.text = format!("{} {}", s.text, tr!("To change it, press other keys."));
                    } else {
                        s.key = self.calls();
                        (s.title, s.text) = (tr!("Press the keys you will speak with").into(), trf!("One key or several together: whatever you press. Now it is {}.", s.key));
                    }
                    s.warn = self.refused.map(String::from);
                    #[cfg(target_os = "macos")]
                    if s.warn.is_none() && !down {
                        s.warn = self.rival_warning();
                    }
                    self.model(&mut s);
                } else {
                    s.done = self.passed;
                    s.key = self.calls();
                    (s.title, s.text) = if self.passed { (tr!("It works").into(), tr!("This is how you will write to Figaro.").into()) } else { (trf!("Press {}", s.key), tr!("A line opens: write in it what to do.").into()) };
                }
            }
            Step::Stop => {
                s.key = tr!("Esc").into();
                say(tr!("Esc stops Figaro"), tr!("Press it once, in any program."));
            }
            Step::Ready => self.ready(brains, &mut s),
        }
        s
    }

    /// The voice key is the one to press here: unless the person only types, or speech
    /// cannot be recognized here at all.
    fn speaks(&self) -> bool {
        if self.mac { self.voice } else { self.hears != Hears::Never }
    }

    /// Windows: the speech model, still to be downloaded or on its way.
    fn model(&self, s: &mut Scene) {
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        if !self.mac && self.hears == Hears::NoModel {
            #[cfg(target_os = "windows")]
            let model = if self.sample { dictation::models::model(dictation::models::DEFAULT_MODEL) } else { crate::voice::offered() };
            #[cfg(not(target_os = "windows"))]
            let model = dictation::models::model(dictation::models::DEFAULT_MODEL);
            match &self.fetch {
                Some(f) => s.hint = Some(trf!("The speech model is downloading: {}%. The voice works once it is here.", (f.part() * 100.0) as u32)),
                None => s.link = Some(trf!("To speak, download the speech model · {} MB", model.bytes / 1_000_000)),
            }
        }
    }

    /// The voice key is held, not pressed once or twice.
    fn holds(&self) -> bool {
        #[cfg(target_os = "macos")]
        {
            use dictation::gesture::Mode;
            self.speaks() && (!self.mac || matches!(self.key.mode, Mode::Hold | Mode::HoldOrDoubleTap))
        }
        #[cfg(not(target_os = "macos"))]
        self.speaks()
    }

    /// How to speak, and when Figaro listens, as the key is set now.
    fn calling(&self, key: &str) -> (String, String) {
        #[cfg(target_os = "macos")]
        if self.mac {
            use dictation::gesture::Mode;
            return match self.key.mode {
                Mode::Hold => (trf!("Hold {} and speak", key), tr!("Figaro listens only while you hold it.").into()),
                Mode::HoldOrDoubleTap => (trf!("Hold {} and speak", key), tr!("Figaro listens only while you hold it. After a double press, until the next one.").into()),
                Mode::Tap => (trf!("Press {} and speak", key), tr!("Figaro listens only until you press it again.").into()),
                Mode::DoubleTap => (trf!("Press {} twice and speak", key), tr!("Figaro listens only until you press it again.").into()),
            };
        }
        (trf!("Hold {} and speak", key), tr!("Figaro listens only while you hold it.").into())
    }

    /// The key or the keys that call Figaro, in words.
    fn calls(&self) -> String {
        if self.speaks() { self.talk.name_on(!self.mac) } else { self.line().into() }
    }

    /// The keys that open the line to type in, in words.
    fn line(&self) -> &'static str {
        if self.mac { tr!("⌥⇧Space") } else { tr!("Ctrl+Alt+Space") }
    }

    /// The last step: what is still missing, or the first command and how it goes.
    fn ready(&self, brains: &providers::Page, s: &mut Scene) {
        let mut say = |title: &str, text: &str| (s.title, s.text) = (title.into(), text.into());
        if let Some(lack) = self.lacks(brains).into_iter().next() {
            s.done = false;
            match lack {
                Lack::Brain(_, standing) if !self.chosen || standing == Standing::Missing => {
                    say(tr!("Almost ready"), tr!("No AI is chosen yet: it is the one that decides what to press."));
                    s.act = Some((tr!("Choose your AI").into(), true));
                }
                Lack::Brain(who, _) => {
                    say(tr!("Almost ready"), &trf!("{} cannot work yet: {}.", who.title(), first_low(&brains.standing(who).1).trim_end_matches('.')));
                    s.act = Some((tr!("Choose your AI").into(), true));
                }
                #[cfg(target_os = "macos")]
                Lack::Model => {
                    say(tr!("Almost ready"), tr!("The speech model of Whisper is not downloaded yet."));
                    s.act = Some((trf!("Download · {} MB", dictation::models::model(&self.key.model).bytes / 1_000_000), true));
                    s.link = Some(tr!("Use Apple's recognition").into());
                }
                #[cfg(target_os = "macos")]
                Lack::Downloading => {
                    say(tr!("Almost ready"), tr!("The speech model is still downloading. Keep the window open: the voice turns on by itself."));
                    s.act = self.fetch.as_ref().map(|f| (trf!("Downloading… {} %", (f.part() * 100.0) as u32), false));
                }
                #[cfg(target_os = "macos")]
                Lack::Access(needs) => {
                    let names: Vec<&str> = needs.iter().map(|n| need_name(*n)).collect();
                    say(tr!("Almost ready"), &trf!("Figaro still needs access: {}.", names.join(", ")));
                    s.act = Some((tr!("Finish access").into(), true));
                }
                #[cfg(target_os = "macos")]
                Lack::Restart => {
                    say(tr!("Restart Figaro to finish"), tr!("macOS lets Figaro see the screen only after a restart."));
                    s.act = Some((tr!("Restart Figaro").into(), true));
                }
            }
            return;
        }
        s.key = if self.mac { self.calls() } else { self.line().into() };
        let voice = self.talk.name_on(!self.mac);
        let text = match self.hears {
            _ if self.mac && self.holds() => trf!("It is in the menu bar. Hold {} and say what to do.", s.key),
            // pressed once or twice, in the words of the step of the key
            _ if self.mac && self.speaks() => trf!("It is in the menu bar. {}.", self.calling(&s.key).0),
            _ if self.mac => trf!("It is in the menu bar. Press {} and write what to do.", s.key),
            Hears::Works => trf!("It is by the clock. Write with {}, or speak while you hold {}.", s.key, voice),
            _ => trf!("It is by the clock. Press {} and write what to do.", s.key),
        };
        (s.title, s.text) = (tr!("Figaro is ready").into(), text);
        self.model(s);
        // the first command may be given right here
        match self.news() {
            Some((kind, words)) if matches!(kind.as_str(), "task_done" | "error") => s.warn = Some(words),
            Some((_, words)) => s.hint = Some(words),
            None => {}
        }
    }

    /// What the pilot said since the last step began, as `pilot::last_event` gives it.
    fn news(&self) -> Option<(String, String)> {
        if self.sample {
            return self.before.as_ref().map(|_| ("done".into(), tr!("Done: Calculator is open.").into()));
        }
        let before = self.before.as_ref()?;
        let now = crate::pilot::last_event();
        (now != *before).then_some(now).flatten().filter(|(k, _)| k != "listening")
    }

    /// The voice, or the typing, is turned on for the first command once nothing is missing.
    fn start(&mut self) {
        self.started = true;
        self.before = Some(crate::pilot::last_event());
        self.error = self.keep(true).err();
        #[cfg(target_os = "macos")]
        if self.error.is_none() && self.voice {
            self.error = crate::pilot::want(true).err();
        }
    }

    /// The button of the step.
    #[cfg_attr(not(target_os = "macos"), allow(unused_variables))]
    fn act(&mut self, ui: &Ui, brains: &mut providers::Page) {
        if self.sample {
            return;
        }
        self.error = None;
        let lack = self.lacks(brains).into_iter().next();
        match (self.step, lack) {
            (Step::Hello, _) => {
                let steps = steps(self.ask_brain.unwrap_or(true), self.mac);
                self.go(steps[1], brains);
            }
            (Step::Ready, Some(Lack::Brain(..))) => {
                self.ask_brain = Some(true);
                self.go(Step::Brain, brains);
            }
            #[cfg(target_os = "macos")]
            (Step::Ready, Some(Lack::Model)) => {
                let model = dictation::models::model(&self.key.model);
                self.fetch = Some(Fetch::start(model, ui.ctx()));
            }
            #[cfg(target_os = "macos")]
            (Step::Ready, Some(Lack::Access(_))) => self.go(Step::Access, brains),
            #[cfg(target_os = "macos")]
            (Step::Access | Step::Ready, Some(Lack::Restart)) => {
                self.stage(Step::Access);
                crate::home::turn_off();
                crate::identity::relaunch();
            }
            _ => {}
        }
    }

    /// The quiet way, as `scene` names it.
    fn link(&mut self, _ui: &Ui, brains: &providers::Page) {
        if self.sample {
            return;
        }
        #[cfg(target_os = "macos")]
        {
            if self.step == Step::Access {
                self.voice = !self.voice;
            } else if self.lacks(brains).first() == Some(&Lack::Model) {
                self.key.engine = dictation::settings::EngineChoice::Apple;
            }
            self.error = self.keep(Setup::load().done).err();
        }
        #[cfg(target_os = "windows")]
        if self.hears == Hears::NoModel && self.fetch.is_none() {
            self.error = None;
            self.fetch = Some(Fetch::start(crate::voice::offered(), _ui.ctx()));
        }
        #[cfg(not(target_os = "macos"))]
        let _ = brains;
    }

    fn go(&mut self, to: Step, brains: &mut providers::Page) {
        self.error = None;
        (self.capture, self.refused, self.passed, self.stopped) = (Default::default(), None, false, None);
        let from = self.step;
        #[cfg_attr(not(target_os = "macos"), allow(unused_mut))]
        let mut to = to;
        // a step with nothing left to do is passed by, either way
        #[cfg(target_os = "macos")]
        if to == Step::Access && self.finished(Step::Access, brains) && !self.sample {
            let steps = steps(self.ask_brain.unwrap_or(true), self.mac);
            if let Some(k) = steps.iter().position(|s| *s == Step::Access) {
                to = if from < to { steps.get(k + 1).copied().unwrap_or(to) } else { steps[k - 1] };
            }
        }
        if !self.sample {
            if from == Step::Brain && self.chosen {
                let who = brains.planner();
                brains.choose(who);
            }
            self.stage(to);
        }
        self.step = to;
        self.started = false;
    }

    /// Keeps the step to come back to after a restart.
    fn stage(&mut self, at: Step) {
        let done = Setup::load().done;
        self.step = at;
        self.error = self.keep(done).err();
    }

    fn keep(&mut self, done: bool) -> Result<(), String> {
        Setup { done, voice: self.voice, stage: self.step, brain: self.chosen, ..Setup::load() }.save()?;
        #[cfg(target_os = "macos")]
        if self.key != self.saved_key {
            crate::ear::save_key(self.key.clone())?;
            self.saved_key = self.key.clone();
        }
        #[cfg(target_os = "windows")]
        if self.talk != crate::ear::load_key() {
            crate::ear::save_key(self.talk)?;
        }
        Ok(())
    }

    /// Over, unless what was chosen cannot be kept. `home::watch` turns the voice on as soon as all is there.
    fn finish(&mut self) -> bool {
        if self.sample {
            return true;
        }
        let kept = self.keep(true);
        #[cfg(target_os = "macos")]
        let kept = kept.and_then(|()| {
            if self.voice {
                crate::pilot::want(true)
            } else {
                std::thread::spawn(crate::home::turn_off);
                Ok(())
            }
        });
        self.error = kept.err();
        self.error.is_none()
    }

    /// The language of the program, beside the cross of the first step: for one who does not read the system's.
    fn language(&mut self, ui: &mut Ui, area: Rect, look: &Look) {
        use lang::Choice;
        let all: Vec<Choice> = std::iter::once(Choice::System).chain(lang::Lang::ALL.map(Choice::Picked)).collect();
        let names: Vec<String> = std::iter::once(tr!("As in the system")).chain(lang::Lang::ALL.map(lang::Lang::name)).map(String::from).collect();
        let at = all.iter().position(|c| *c == if self.sample { Choice::System } else { lang::choice() }).unwrap_or(0);
        let shown = lang::now().name();
        let w = kit::width(ui.painter(), shown, reg(NOTE)) + 64.0;
        let r = Rect::from_min_size(pos2(area.right() - 56.0 - w, area.top() + 10.0), vec2(w, 36.0));
        let resp = kit::press(ui, r, ui.scope_id().with("language"), tr!("Language of the program"));
        let p = ui.painter();
        p.rect(r, 18.0, look.card, Stroke::new(1.0, if resp.hovered() { look.accent.gamma_multiply(0.6) } else { look.border }), StrokeKind::Inside);
        if resp.has_focus() {
            p.rect_stroke(r.expand(3.0), 21.0, Stroke::new(2.0, look.accent.gamma_multiply(0.5)), StrokeKind::Inside);
        }
        art::icon(p, Icon::Globe, pos2(r.left() + 20.0, r.center().y), 16.0, look.gray);
        kit::line(p, pos2(r.left() + 34.0, r.center().y), Align2::LEFT_CENTER, shown, reg(NOTE), look.text, w);
        art::icon(p, Icon::Chevron, pos2(r.right() - 18.0, r.center().y), 12.0, look.gray);
        let row = kit::Pressed { row: true, segment: None, extra: false, resp };
        if let Some(k) = kit::choices(&row, look, &names, Some(at)).filter(|_| !self.sample) {
            self.error = lang::choose(all[k]).err().map(|e| e.to_string());
            ui.ctx().request_repaint();
        }
    }

    fn art(&mut self, ui: &Ui, field: Rect, look: &Look) {
        let r = CornerRadius { nw: ROUND, ne: ROUND, sw: 0, se: 0 };
        ui.painter().rect_filled(field, r, dots::FIELD);
        let p = ui.painter().with_clip_rect(field);
        match self.step {
            Step::Hello => self.show.show(ui, field, ROUND as f32, self.mac, self.mac || self.hears != Hears::Never),
            Step::Key => plain::keyboard(&p, field, self.mac, &self.lit(), self.capture.down()),
            Step::Stop => {
                let word = if self.stopped.is_some() { tr!("Stopped") } else { tr!("Working…") };
                plain::stop(&p, field, self.mac, self.stopped.unwrap_or_else(|| self.worked(ui)), self.stopped.is_some() && ui.input(|i| i.key_down(egui::Key::Escape)), word);
            }
            _ => plain::home(&p, field, self.mac),
        }
        // the card's edge goes over the drawing
        ui.painter().rect_stroke(field, r, Stroke::new(1.0, look.border), StrokeKind::Inside);
    }

    /// The keys of the keyboard to light: those pressed so far, else those chosen.
    fn lit(&self) -> Vec<u16> {
        match self.capture.seen() {
            [] if self.speaks() => self.talk.codes(),
            [] => self.line_keys(),
            seen => seen.to_vec(),
        }
    }

    /// The list of the step. Gives its height.
    fn list(&mut self, ui: &mut Ui, top: Pos2, brains: &mut providers::Page, look: &Look) -> f32 {
        let row = |k: usize| Rect::from_min_size(pos2(top.x - LIST_W / 2.0, top.y + k as f32 * (ROW_H + 8.0)), vec2(LIST_W, ROW_H));
        if self.step == Step::Brain {
            for (k, (who, logo, _)) in THINKERS.into_iter().enumerate() {
                let (standing, said) = brains.standing(who);
                let mine = self.chosen && who == brains.planner();
                let about = match who {
                    _ if mine && !matches!(standing, Standing::Works | Standing::Looking) => said,
                    Thinker::Claude => tr!("More accurate. With a Claude subscription.").into(),
                    Thinker::Codex => tr!("More accurate. With a ChatGPT subscription.").into(),
                    Thinker::Ollama => tr!("Free and offline, but makes more mistakes.").into(),
                };
                let tail = match standing {
                    Standing::Works if mine => End::Tick,
                    Standing::Works => End::Button(tr!("Choose"), None),
                    Standing::Looking => End::Word(tr!("Checking…")),
                    _ => End::Button(brains.mend_word(who, standing), brains.pulling(who)),
                };
                let main = !self.finished(Step::Brain, brains) && standing == Standing::Works;
                if listed(ui, row(k), |p, c| art::logo(p, logo, c, 32.0, look.dark), who.title(), &about, tail, main, look) && !self.sample {
                    self.error = None;
                    self.chosen = true;
                    if who != brains.planner() {
                        brains.choose(who);
                    }
                    if standing != Standing::Works {
                        brains.mend(who, standing, ui.ctx());
                    }
                    self.error = self.keep(Setup::load().done).err();
                }
            }
        }
        #[cfg(target_os = "macos")]
        if self.step == Step::Access {
            let next = self.missing();
            for (k, need) in self.needed().into_iter().enumerate() {
                let (icon, name, why) = match need {
                    Need::Microphone => (Icon::Mic, tr!("Microphone"), tr!("To hear you while the key is held")),
                    Need::Speech => (Icon::Chats, tr!("Speech Recognition"), tr!("To turn speech into text on this Mac")),
                    Need::Accessibility => (Icon::Tool, tr!("Accessibility"), if self.voice { tr!("To feel the voice key, click and type") } else { tr!("To click and type") }),
                    Need::Screen => (Icon::Eye, tr!("Screen Recording"), tr!("To see what is on the screen")),
                };
                let tail = if self.given(need) { End::Tick } else { End::Button(tr!("Allow"), None) };
                if listed(ui, row(k), |p, c| art::icon(p, icon, c, 24.0, hot(look)), name, why, tail, Some(need) == next, look) && !self.sample {
                    ask(need);
                }
            }
        }
        self.rows() as f32 * (ROW_H + 8.0) - 8.0
    }
}

fn hears() -> Hears {
    #[cfg(target_os = "windows")]
    {
        let now = crate::voice::choice::now();
        match now.used {
            Some(_) => Hears::Works,
            None if now.no_whisper.is_some() => Hears::Never,
            None => Hears::NoModel,
        }
    }
    #[cfg(not(target_os = "windows"))]
    Hears::Works
}

/// What stands at the end of a row.
enum End {
    Tick,
    Word(&'static str),
    /// A button, filled as far as its work has come.
    Button(&'static str, Option<f32>),
}

/// A row of the lists here: a sign, a name, a line about it and what can be done. True: it was.
#[allow(clippy::too_many_arguments)]
fn listed(ui: &mut Ui, r: Rect, sign: impl Fn(&egui::Painter, Pos2), name: &str, about: &str, end: End, main: bool, look: &Look) -> bool {
    let p = &ui.painter().clone();
    p.rect(r, 14.0, look.card, Stroke::new(1.0, look.border), StrokeKind::Inside);
    sign(p, pos2(r.left() + 30.0, r.center().y));
    let (right, mut hit) = (r.right() - 10.0, false);
    let taken = match end {
        End::Tick => {
            let c = pos2(right - 18.0, r.center().y);
            p.circle_filled(c, 13.0, GOOD);
            art::icon(p, Icon::Check, c, 17.0, Color32::WHITE);
            44.0
        }
        End::Word(word) => {
            kit::line(p, pos2(right - 8.0, r.center().y), Align2::RIGHT_CENTER, word, reg(NOTE), look.gray, 140.0);
            kit::width(p, word, reg(NOTE)) + 20.0
        }
        End::Button(word, part) => {
            let w = kit::width(p, word, med(BODY)) + 32.0;
            let weight = part.map_or(if main { kit::Weight::Main } else { kit::Weight::Quiet }, kit::Weight::Progress);
            // several rows have the same word on the button
            let ui = &ui.new_child(egui::UiBuilder::new().id_salt(name).max_rect(r));
            hit = kit::button(ui, Rect::from_min_size(pos2(right - w, r.center().y - 15.0), vec2(w, 30.0)), word, weight, true, look);
            w + 12.0
        }
    };
    let (x, room) = (r.left() + 58.0, r.width() - 68.0 - taken);
    kit::line(p, pos2(x, r.center().y - 9.0), Align2::LEFT_CENTER, name, med(BODY), look.text, room);
    kit::line(p, pos2(x, r.center().y + 10.0), Align2::LEFT_CENTER, about, reg(SMALL), look.gray, room);
    hit
}

/// Figaro's colour for words on this card.
fn hot(look: &Look) -> Color32 {
    if look.dark { BRIGHT } else { ACCENT }
}

/// The title, with the key in it in Figaro's colour.
fn titled(p: &egui::Painter, c: Pos2, text: &str, key: &str, look: &Look, w: f32) {
    let ink = |color| egui::TextFormat { font_id: med(20.0), color, ..Default::default() };
    let mut job = egui::text::LayoutJob::default();
    match text.split_once(key).filter(|_| !key.is_empty()) {
        Some((a, b)) => {
            job.append(a, 0.0, ink(look.text));
            job.append(key, 0.0, ink(hot(look)));
            job.append(b, 0.0, ink(look.text));
        }
        None => job.append(text, 0.0, ink(look.text)),
    }
    job.wrap = egui::text::TextWrapping { max_width: w, max_rows: 1, ..Default::default() };
    let g = p.layout_job(job);
    p.galley(c - g.size() / 2.0, g, look.text);
}

#[cfg(target_os = "macos")]
fn need_name(n: Need) -> &'static str {
    match n {
        Need::Microphone => tr!("the microphone"),
        Need::Speech => tr!("speech recognition"),
        Need::Accessibility => tr!("clicks and typing"),
        Need::Screen => tr!("the screen"),
    }
}

/// Asks macOS for one thing: its own request, or the list in System Settings.
#[cfg(target_os = "macos")]
fn ask(need: Need) {
    match need {
        Need::Microphone => super::access::ask_microphone(),
        Need::Speech => super::access::ask_speech(),
        Need::Accessibility => super::beside::ask(crate::allow::List::Accessibility),
        Need::Screen => super::beside::ask(crate::allow::List::Screen),
    }
}

#[cfg(target_os = "macos")]
impl Guide {
    /// “Auto” of the settings is shown as what it is: Whisper when a model is here, else
    /// the one that comes with Figaro, else Apple's: neither needs a download. Going back and forth changes nothing of it.
    fn settle_engine(&mut self) {
        use dictation::models::{model, MODELS};
        use dictation::settings::EngineChoice;
        if self.key.engine == EngineChoice::Automatic {
            match MODELS.iter().find(|m| m.installed().is_some()) {
                Some(m) if model(&self.key.model).installed().is_none() => (self.key.engine, self.key.model) = (EngineChoice::Whisper, m.id.into()),
                Some(_) => self.key.engine = EngineChoice::Whisper,
                None if dictation::engine::quick_hears(self.key.language.as_deref()) => self.key.engine = EngineChoice::Quick,
                None => self.key.engine = EngineChoice::Apple,
            }
        }
    }

    fn apple(&self) -> bool {
        self.key.engine == dictation::settings::EngineChoice::Apple
    }

    /// Screen Recording is given, and only a new process of Figaro would see it.
    fn restart_needed(&self) -> bool {
        !self.sample && self.needs.screen && !crate::desktop::permissions().screen
    }

    fn needed(&self) -> Vec<Need> {
        let mut all = Vec::new();
        if self.voice {
            all.push(Need::Microphone);
            if self.apple() {
                all.push(Need::Speech);
            }
        }
        all.extend([Need::Accessibility, Need::Screen]);
        all
    }

    fn given(&self, need: Need) -> bool {
        let n = &self.needs;
        match need {
            Need::Microphone => n.microphone,
            Need::Speech => n.speech,
            Need::Accessibility => n.accessibility,
            Need::Screen => n.screen,
        }
    }

    fn missing(&self) -> Option<Need> {
        self.needed().into_iter().find(|x| !self.given(*x))
    }

    fn rival_warning(&self) -> Option<String> {
        if self.key.key == HoldKey::FN && self.rivals.2 {
            Some(tr!("macOS uses fn itself: it may answer this key too. Choose another one.").into())
        } else if !self.rivals.1.is_empty() {
            Some(trf!("{} may answer the same key. If it does, choose another one.", self.rivals.1.join(", ")))
        } else {
            None
        }
    }
}

fn first_low(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_lowercase().chain(c).collect()).unwrap_or_default()
}

/// Lines of text in the middle. Gives their height.
fn words(p: &egui::Painter, top: Pos2, text: &str, font: egui::FontId, ink: Color32, w: f32) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    let mut job = egui::text::LayoutJob::simple(text.into(), font, ink, w);
    job.halign = egui::Align::Center;
    let g = p.layout_job(job);
    let h = g.size().y;
    p.galley(top, g, ink);
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ai_is_a_step_only_when_it_is_asked_for() {
        let mac = cfg!(target_os = "macos");
        let s = steps(false, mac);
        assert_eq!((s[0], s[s.len() - 1]), (Step::Hello, Step::Ready));
        assert_eq!(s.contains(&Step::Access), mac);
        assert!(s.contains(&Step::Stop) && !s.contains(&Step::Brain));
        assert!(steps(true, mac).contains(&Step::Brain) && steps(true, mac).is_sorted());
    }

    /// Without a recognizer on Windows no step speaks of the voice; with one its key is named.
    #[test]
    fn the_voice_is_promised_on_windows_only_when_it_works() {
        let brains = providers::Page::demo("");
        let scene = |step: &str| Guide::demo(step).unwrap().scene(&brains);
        for step in ["hello", "key", "ready"] {
            let said = |end: &str| scene(&format!("{step}{end}")).text;
            assert_ne!(said("-windows"), said("-windows-voice"), "{step}");
            assert!(!said("-windows").contains(tr!("right Alt")), "{step}");
        }
        assert!(scene("key-windows-voice").text.contains(tr!("right Alt")));
        // a model can be downloaded right there
        assert!(scene("key-windows-model").link.is_some() && scene("ready-windows-model").link.is_some());
        assert!(scene("key-windows-voice").link.is_none() && scene("key-windows").link.is_none());
    }

    #[test]
    fn the_keys_pressed_are_lit_and_named() {
        let brains = providers::Page::demo("");
        for end in ["", "-windows-voice"] {
            let held = Guide::demo(&format!("key-held{end}")).unwrap();
            assert_eq!(held.lit(), held.capture.down());
            assert!(!held.lit().is_empty() && held.scene(&brains).title == held.scene(&brains).key);
            let done = Guide::demo(&format!("key-done{end}")).unwrap();
            assert_eq!(done.lit(), done.talk.codes());
            assert!(done.scene(&brains).title.contains(&done.calls()));
            assert!(Guide::demo(&format!("key-refused{end}")).unwrap().scene(&brains).warn.is_some());
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn what_is_missing_is_asked_for_one_by_one() {
        use crate::home::Needs;
        use dictation::settings::EngineChoice;
        let mut g = Guide::demo("access").unwrap();
        g.key.engine = EngineChoice::Whisper;
        g.needs = Needs::default();
        assert_eq!(g.missing(), Some(Need::Microphone));
        g.needs.microphone = true;
        // only Apple's recognition asks macOS for something
        assert_eq!(g.missing(), Some(Need::Accessibility));
        g.key.engine = EngineChoice::Quick;
        assert_eq!(g.missing(), Some(Need::Accessibility));
        g.key.engine = EngineChoice::Apple;
        assert_eq!(g.missing(), Some(Need::Speech));
        g.voice = false;
        (g.needs.accessibility, g.needs.microphone) = (true, false);
        assert_eq!(g.missing(), Some(Need::Screen));
        g.needs.screen = true;
        assert_eq!(g.missing(), None);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn going_back_and_forth_changes_nothing_that_was_not_chosen() {
        use dictation::settings::EngineChoice;
        let mut brains = providers::Page::demo("");
        for engine in [EngineChoice::Whisper, EngineChoice::Quick, EngineChoice::Apple] {
            let mut g = Guide::demo("key").unwrap();
            g.key.engine = engine;
            let before = g.key.clone();
            g.go(Step::Access, &mut brains);
            g.go(Step::Key, &mut brains);
            g.go(Step::Hello, &mut brains);
            g.go(Step::Key, &mut brains);
            assert_eq!(g.key, before);
            assert!(g.voice);
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn ready_means_the_same_with_a_voice_and_without() {
        let brains = providers::Page::demo("");
        for voice in [true, false] {
            let mut g = Guide::demo("ready").unwrap();
            g.voice = voice;
            assert!(g.lacks(&brains).is_empty(), "{voice}");
            (g.needs.accessibility, g.needs.screen) = (false, false);
            assert_eq!(g.lacks(&brains), [Lack::Access(vec![Need::Accessibility, Need::Screen])], "{voice}");
            let s = g.scene(&brains);
            assert!(!s.done && s.act.is_some(), "{voice}: {}", s.title);
            assert_ne!(s.title, tr!("Figaro is ready"));
        }
    }

    #[test]
    fn an_ai_that_does_not_work_is_never_passed_as_ready() {
        let brains = providers::Page::demo("");
        let mut g = Guide::demo("ready").unwrap();
        g.sample = false;
        g.chosen = false;
        assert!(matches!(g.lacks(&brains).first(), Some(Lack::Brain(..))));
    }
}
