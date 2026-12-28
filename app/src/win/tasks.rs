//! Workspace: the current session, a command, and task history with observed evidence.
use super::art::Icon;
use super::engine::Engine;
use super::kit::{Lead, Row, Rows, Tail};
use super::look::{GOOD, TILE_ORANGE, WARN};
#[cfg(target_os = "macos")]
use super::work;
use crate::activity::{explain, step_words, told, Run, Step, Told};
#[cfg(target_os = "macos")]
use crate::home::{self, Live, Shared};
use crate::{tr, trf};
use eframe::egui::{Color32, Ui};

#[derive(Default)]
pub struct Page {
    /// The open task, by its place from the first kept; None: the last one.
    open: Option<usize>,
    /// All of them are closed.
    shut: bool,
    say: super::say::Line,
    /// The pilot's commands, and when its log was read last.
    told: Vec<Told>,
    read: Option<std::time::Instant>,
    filter: Filter,
    #[cfg(target_os = "macos")]
    controls: bool,
}

/// One entry of the list: a command given to Figaro, or a run of a program in a chat.
enum Entry<'a> {
    Told(&'a Told),
    Run(&'a Run),
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Filter {
    #[default]
    All,
    Attention,
    Completed,
}

/// A step whose result was not confirmed. Once the step was carried out, what was checked
/// before it (the control under the pointer, the wait) says nothing of the result.
fn doubtful(s: &Step) -> bool {
    let done = s.status.as_deref() == Some("succeeded");
    s.checks.iter().any(|(kind, verdict, _)| verdict != "confirmed" && !(done && matches!(kind.as_str(), "target" | "readiness")))
}

/// Is there a result nobody confirmed? A refused or failed step that was put right does not
/// count: Figaro looks again and goes on. One that may have taken effect counts until the
/// same step is confirmed.
fn uncertain(steps: &[Step]) -> bool {
    let well = |s: &Step| s.status.as_deref() == Some("succeeded") && !doubtful(s);
    let same = |a: &Step, b: &Step| if a.words.is_empty() { a.cmd == b.cmd } else { a.words == b.words };
    steps.iter().enumerate().filter(|(_, s)| doubtful(s)).any(|(i, s)| {
        let unclear = s.status.as_deref() == Some("succeeded") || s.code.as_deref() == Some("expect_unavailable");
        !steps[i + 1..].iter().any(|l| well(l) && (!unclear || same(s, l)))
    })
}

fn checked(steps: &[Step]) -> bool {
    steps.iter().any(|s| !s.checks.is_empty())
}

impl Entry<'_> {
    fn matches(&self, filter: Filter) -> bool {
        let (finished, ok, steps) = match self {
            Entry::Told(t) => (t.end.is_some(), t.end.as_ref().is_some_and(|e| e.0), t.steps.as_slice()),
            Entry::Run(r) => (r.finished, r.succeeded(), r.steps.as_slice()),
        };
        match filter {
            Filter::All => true,
            Filter::Attention => (finished && !ok) || uncertain(steps),
            Filter::Completed => finished && ok && !uncertain(steps),
        }
    }

    fn clock(&self) -> &str {
        match self {
            Entry::Told(t) => &t.clock,
            Entry::Run(r) => &r.clock,
        }
    }
}

/// A task as the person knows it: the pilot and the command line name theirs by number.
fn title(scenario: &str) -> String {
    if scenario.starts_with("pilot-") {
        tr!("Your command").into()
    } else if scenario.is_empty() || scenario.starts_with("cli-") {
        tr!("Task from a chat").into()
    } else {
        scenario.into()
    }
}

/// How it ended. `gray`: for one that says it is done and has nothing to show for it.
fn told_ending(t: &Told, gray: Color32) -> (Icon, Color32, &'static str) {
    match t.end {
        None if t.asks.is_some() => (Icon::Clock, WARN, tr!("waits for you")),
        None => (Icon::Play, TILE_ORANGE, tr!("going on")),
        Some((true, ..)) if uncertain(&t.steps) => (Icon::Info, WARN, tr!("needs review")),
        Some((true, ..)) => (Icon::Check, if checked(&t.steps) { GOOD } else { gray }, tr!("reported complete")),
        Some((false, ..)) if t.stopped => (Icon::Pause, WARN, tr!("stopped")),
        Some(_) => (Icon::Close, Color32::from_rgb(0xe0, 0x45, 0x45), tr!("did not work")),
    }
}

fn ending(r: &Run, gray: Color32) -> (Icon, Color32, &'static str) {
    if !r.finished {
        (Icon::Play, TILE_ORANGE, tr!("going on"))
    } else if r.succeeded() && uncertain(&r.steps) {
        (Icon::Info, WARN, tr!("needs review"))
    } else if r.succeeded() {
        (Icon::Check, if checked(&r.steps) { GOOD } else { gray }, tr!("steps finished"))
    } else if r.stopped_by_person() {
        (Icon::Pause, WARN, tr!("stopped"))
    } else {
        (Icon::Close, Color32::from_rgb(0xe0, 0x45, 0x45), tr!("did not work"))
    }
}

/// Beside “stopped” and “did not work”: something may have been done all the same.
fn doubt(ended: bool, ok: bool, steps: &[Step]) -> String {
    if ended && !ok && uncertain(steps) { format!(" · {}", tr!("not every result was confirmed")) } else { String::new() }
}

/// What was looked at, and what came of it.
fn check_words(kind: &str, verdict: &str) -> String {
    let label = match kind {
        "screen_change" => tr!("Screen change"),
        "text_value" => tr!("Text in the field"),
        "control_state" => tr!("Control state"),
        "window" => tr!("Window state"),
        "target" => tr!("Control under the pointer"),
        "readiness" => tr!("Waiting before the step"),
        _ => tr!("Result check"),
    };
    let state = match (kind, verdict) {
        ("target", "confirmed") => tr!("the right one"),
        ("target", "contradicted") => tr!("another one, nothing was pressed"),
        ("readiness", "confirmed") => tr!("it came"),
        ("readiness", "contradicted") => tr!("it did not come, nothing was pressed"),
        (_, "confirmed") => tr!("observed"),
        (_, "contradicted") => tr!("expected result not observed"),
        _ => tr!("not confirmed"),
    };
    format!("{label}: {state}")
}

/// The steps that worked, in words: “2 of 3 steps”.
fn count(r: &Run) -> String {
    let well = r.steps.iter().filter(|s| s.status.as_deref() == Some("succeeded")).count();
    trf!("steps done: {} of {}", well, r.steps.len())
}

fn step(ui: &Ui, rows: &mut Rows, s: &Step, place: (bool, bool, bool)) {
    let (icon, ink) = match s.status.as_deref() {
        None => (Icon::Clock, rows.look.gray),
        Some("succeeded") if doubtful(s) => (Icon::Info, WARN),
        Some("succeeded") => (Icon::Check, GOOD),
        Some("interrupted") => (Icon::Pause, WARN),
        Some("skipped") => (Icon::Chevron, rows.look.gray),
        _ => (Icon::Close, rows.look.red),
    };
    let words = if s.words.is_empty() { step_words(&s.cmd) } else { s.words.clone() };
    let mut note = match s.code.as_deref() {
        Some(code) => Some(explain(code)).filter(|t| !t.is_empty()).unwrap_or(code).to_string(),
        None => String::new(),
    };
    // what the engine tells the agent after a stop is not for the person
    let stopped = matches!(s.code.as_deref(), Some("stop" | "user_input"));
    if !s.message.is_empty() && !stopped {
        note = if note.is_empty() { s.message.clone() } else { format!("{note}. {}", s.message) };
    }
    if s.status.is_some() {
        let evidence = if s.checks.is_empty() {
            if s.status.as_deref() == Some("succeeded") { tr!("No independent check was recorded.").to_string() } else { String::new() }
        } else {
            s.checks.iter().map(|(kind, verdict, detail)| {
                let said = check_words(kind, verdict);
                if detail.is_empty() { said } else { format!("{said} — {detail}") }
            }).collect::<Vec<_>>().join("\n")
        };
        if !evidence.is_empty() {
            if !note.is_empty() { note.push('\n'); }
            note.push_str(&evidence);
        }
    }
    let ms = s.exec_ms + s.wait_ms;
    let took = trf!("{} s", lang::decimal(format!("{:.1}", ms / 1000.0)));
    // what it typed may have stars of its own
    rows.item(ui, Some((icon, ink)), &words.replace("**", "* *"), &note, if s.status.is_some() && ms > 0.0 { &took } else { "" }, place);
}

impl Page {
    /// Gives the page wanted to finish what the voice lacks.
    pub fn show(&mut self, ui: &mut Ui, rows: &mut Rows, engine: &Engine, #[cfg(target_os = "macos")] (shared, work): (&Shared, &mut work::Page)) -> Option<Lack> {
        self.read_log(engine);
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
        let current = self.told.last().filter(|t| t.end.is_none());
        super::session::show(ui, rows, engine, current.map(|t| t.text.as_str()), current.and_then(|t| t.asks.as_deref()));
        rows.caption(ui, tr!("Give it a task"));
        self.say.show(ui, rows, engine.sample);
        #[cfg(target_os = "macos")]
        let access = voice(ui, rows, shared, work, engine.sample, &mut self.controls);
        #[cfg(not(target_os = "macos"))]
        let access = None;
        if engine.act.runs.is_empty() && self.told.is_empty() {
            rows.caption(ui, tr!("For example"));
            let first = crate::trf!("Open {} and write hello", super::notes());
            let all = [first.as_str(), tr!("Find tomorrow's weather"), tr!("Sort my Downloads")];
            for (k, t) in all.iter().enumerate() {
                let row = Row::new(Lead::Icon(Icon::Pencil), t, "", Tail::Button(tr!("Use")));
                if rows.row(ui, row, (k == 0, k == 2)).row {
                    self.say.fill(t);
                    ui.ctx().request_repaint();
                }
            }
            rows.note(ui, tr!("Say it, type it above or write it in a chat. Every step will show up here."));
            return access;
        }
        let told = std::mem::take(&mut self.told);
        let mut all: Vec<Entry> = engine.act.runs.iter().filter(|r| !r.scenario.starts_with("pilot-")).map(Entry::Run).chain(told.iter().map(Entry::Told)).collect();
        // one day's clocks, as text, keep their order; a run of a chat comes after the command it served
        if !engine.sample {
            all.sort_by(|a, b| a.clock().cmp(b.clock()));
        }
        self.entries(ui, rows, &all, engine.sample);
        self.told = told;
        access
    }

    /// The pilot writes its log as it goes: read anew twice a second.
    fn read_log(&mut self, engine: &Engine) {
        if self.read.is_some_and(|t| t.elapsed() < std::time::Duration::from_millis(500)) {
            return;
        }
        self.read = Some(std::time::Instant::now());
        let log = if engine.sample {
            let mut log = if engine.act.runs.is_empty() { String::new() } else { DEMO.to_string() };
            if engine.act.tasks > 0 {
                log.push_str(r#"
{"type":"task","text":"Create a note called Summary","clock":"09:50:00","went_on":false}
"#);
            }
            log
        } else { crate::pilot::log_text() };
        self.told = told(&log);
    }

    fn entries(&mut self, ui: &mut Ui, rows: &mut Rows, all: &[Entry], sample: bool) {
        rows.caption(ui, tr!("Task history"));
        let choices = [tr!("All tasks"), tr!("Needs attention"), tr!("Completed")];
        let chosen = match self.filter { Filter::All => 0, Filter::Attention => 1, Filter::Completed => 2 };
        let w = super::kit::segments_width(ui.painter(), &choices);
        let r = eframe::egui::Rect::from_min_size(eframe::egui::pos2(rows.x, rows.y), eframe::egui::vec2(w, 34.0));
        if let Some(i) = super::kit::segments(ui, r, ui.scope_id().with("task-filter"), &choices, chosen, &rows.look) {
            self.filter = [Filter::All, Filter::Attention, Filter::Completed][i];
        }
        rows.y += 44.0;
        let visible: Vec<usize> = all.iter().enumerate().filter_map(|(k, e)| e.matches(self.filter).then_some(k)).collect();
        let Some(&first_visible) = visible.first() else {
            rows.prose(ui, tr!("No tasks match this view."), (true, true));
            return;
        };
        let last_visible = *visible.last().unwrap();
        let last = all.len() - 1;
        let opened = (!self.shut).then(|| self.open.unwrap_or(last));
        let latest_told = all.iter().rposition(|e| matches!(e, Entry::Told(_)));
        for (k, e) in all.iter().enumerate().rev().filter(|(k, _)| visible.contains(k)) {
            let open = opened.filter(|k| visible.contains(k)).unwrap_or(last_visible) == k && !self.shut;
            let first = k == last_visible;
            let end = k == first_visible;
            let r = match e {
                Entry::Told(t) => {
                    let go_on = latest_told == Some(k) && matches!(t.end, Some((false, _, true)));
                    if self.told_row(ui, rows, t, k, (first, end, open), go_on, sample) {
                        (self.open, self.shut) = (Some(k).filter(|_| k != last), open);
                    }
                    continue;
                }
                Entry::Run(r) => r,
            };
            let (icon, ink, word) = ending(r, rows.look.gray);
            let note = format!("{} · {}{} · {}", r.clock, word, doubt(r.finished, r.succeeded(), &r.steps), count(r));
            let pressed = ui.push_id(k, |ui| rows.row(ui, Row::new(Lead::Mark(icon, ink), &title(&r.scenario), &note, Tail::Fold(open)), (first, end && !open)).row).inner;
            if open {
                let mut lines: Vec<String> = r.protocol_errors.iter().map(|e| trf!("The command was not understood: {}", e)).collect();
                if r.escalation.is_some() && !r.stopped_by_person() {
                    lines.push(tr!("Review what happened before choosing the next action.").into());
                }
                if r.steps.is_empty() && lines.is_empty() {
                    lines.push(tr!("No steps yet.").into());
                }
                let all = r.steps.len() + lines.len();
                for (i, s) in r.steps.iter().enumerate() {
                    step(ui, rows, s, (i == 0, i + 1 == all, end && i + 1 == all));
                }
                for (i, l) in lines.iter().enumerate() {
                    let i = r.steps.len() + i;
                    rows.item(ui, Some((Icon::Info, rows.look.gray)), &l.replace("**", "* *"), "", "", (i == 0, i + 1 == all, end && i + 1 == all));
                }
            }
            if pressed {
                (self.open, self.shut) = (Some(k).filter(|_| k != last), open);
            }
        }
    }

    /// A command: what was said, how it ended, and when open its steps and what came of it.
    /// True: the row was pressed.
    #[allow(clippy::too_many_arguments)]
    fn told_row(&mut self, ui: &mut Ui, rows: &mut Rows, t: &Told, k: usize, (first, end, open): (bool, bool, bool), go_on: bool, sample: bool) -> bool {
        let (icon, ink, word) = told_ending(t, rows.look.gray);
        let well = t.steps.iter().filter(|s| s.status.as_deref() == Some("succeeded")).count();
        let mut note = format!("{} · {}{}", t.clock, word, doubt(t.end.is_some(), t.end.as_ref().is_some_and(|e| e.0), &t.steps));
        if !t.steps.is_empty() {
            note = trf!("{} · steps done: {} of {}", note, well, t.steps.len());
        }
        if t.went_on {
            note = trf!("{} · continued", note);
        }
        let row = Row::new(Lead::Mark(icon, ink), &t.text, note.trim_start_matches(" · "), Tail::Fold(open)).extra(go_on.then_some((Icon::Play, tr!("Go on"))));
        let pressed = ui.push_id(("told", k), |ui| rows.row(ui, row, (first, end && !open))).inner;
        if pressed.extra && !sample {
            std::thread::spawn(|| crate::ear::say(tr!("go on"), || {}));
        }
        if open {
            let said = t.end.as_ref().map(|(_, summary, _)| (icon, ink, summary.clone()));
            let all = t.steps.len() + said.is_some() as usize + (t.steps.is_empty() && said.is_none()) as usize;
            for (i, s) in t.steps.iter().enumerate() {
                step(ui, rows, s, (i == 0, i + 1 == all, end && i + 1 == all));
            }
            let i = t.steps.len();
            match said {
                Some((icon, ink, summary)) => rows.item(ui, Some((icon, ink)), &summary.replace("**", "* *"), "", "", (i == 0, true, end)),
                None if t.steps.is_empty() => rows.item(ui, Some((Icon::Info, rows.look.gray)), tr!("No steps yet."), "", "", (true, true, end)),
                None => {}
            }
        }
        pressed.row && !pressed.extra
    }
}

/// The pilot's log of a morning, made up: for the picture of the page.
const DEMO: &str = r#"
{"type":"task","text":"Open Notes and write the shopping list","clock":"09:41:12","went_on":false}
{"type":"engine","event":{"type":"result","step":1,"command":"open Notes","status":"succeeded"}}
{"type":"engine","event":{"type":"result","step":2,"command":"key cmd+n","status":"succeeded"}}
{"type":"plan","do":["open Notes","key cmd+n"]}
{"type":"engine","event":{"type":"result","step":1,"command":"text Milk, bread, eggs","status":"succeeded","checks":[{"kind":"text_value","verdict":"confirmed","detail":"The field contains the entered text."}]}}
{"type":"plan","do":["type «Milk, bread, eggs»"]}
{"type":"task_done","ok":true,"left":false,"summary":"The list is in a new note: milk, bread, eggs."}
{"type":"task","text":"In Calculator, compute 12 × 7 and tell me the result","clock":"09:44:03","went_on":false}
{"type":"engine","event":{"type":"result","step":1,"command":"click 238,349","status":"succeeded"}}
{"type":"engine","event":{"type":"result","step":2,"command":"click 254,349","status":"interrupted","code":"stop","message":"The person stopped the run. Do not go on unless they ask."}}
{"type":"plan","do":["click «1»","click «2»"]}
{"type":"task_done","ok":false,"left":true,"state":"canceled","summary":"Stopped: you clicked or pressed a key."}
{"type":"task","text":"Set the note title to Summary","clock":"09:48:16","went_on":false}
{"type":"engine","event":{"type":"result","step":1,"command":"set 200,180 to Summary","status":"succeeded","checks":[{"kind":"text_value","verdict":"uncertain","detail":"The field value is not readable."}],"metrics":{"execution_ms":80,"barrier_wait_ms":120}}}
{"type":"plan","do":["Set the title to Summary"]}
{"type":"task_done","ok":true,"left":false,"summary":"The title is typed, but it could not be read back."}
"#;

/// The large buttons, and what keeps the voice from working. True: “Access” is wanted.
#[cfg(target_os = "macos")]
fn voice(ui: &Ui, rows: &mut Rows, shared: &Shared, work: &mut work::Page, sample: bool, open: &mut bool) -> Option<Lack> {
    let l: Live = shared.lock().unwrap().clone();
    let hears = l.needs.microphone && l.needs.speech;
    let on = l.ear && l.pilot && hears;
    let listens = match () {
        _ if l.busy => tr!("One moment…"),
        _ if on => tr!("Yes"),
        _ if l.ear && l.checked && !l.needs.microphone => tr!("No access"),
        _ if l.ear && l.checked && !hears => tr!("Nothing to recognize with"),
        _ if l.ear => tr!("Hears, does not act"),
        _ => tr!("No"),
    };
    let (speak, fast) = (work.brain.speak, work.fast());
    let all = [
        (Icon::Mic, tr!("Listens"), listens, on),
        (Icon::Volume, tr!("Replies"), if speak { tr!("Aloud") } else { tr!("In text") }, speak),
        (Icon::Speed, tr!("Pace"), if fast { tr!("Fast") } else { tr!("Calmly") }, fast),
    ];
    let mut access = None;
    rows.gap();
    let summary = format!("{} · {} · {}", listens, if speak { tr!("Aloud") } else { tr!("In text") }, if fast { tr!("Fast") } else { tr!("Calmly") });
    if rows.row(ui, Row::new(Lead::Icon(Icon::Mic), tr!("Voice and pace"), &summary, Tail::Fold(*open)), (true, true)).row {
        *open = !*open;
    }
    if *open {
        rows.gap();
        match rows.tiles(ui, &all) {
            Some(0) if sample || l.busy || !l.checked => {}
            Some(0) if on => turn(shared, false, ui),
            Some(0) => access = enable(shared, ui),
            Some(1) => work.set_speak(!speak),
            Some(_) => work.set_fast(!fast),
            None => {}
        }
    }
    let wanted = on || sample || crate::setup::Setup::load().voice;
    if let Some(e) = &l.error {
        rows.note_in(ui, &trf!("It did not turn on: {}", e), rows.look.red);
    } else if l.checked && wanted && lack(&l.needs) == Some(Lack::Access) {
        rows.gap();
        let row = Row::new(Lead::Mark(Icon::Lock, WARN), tr!("Access is still needed"), tr!("The voice turns on by itself once it is there"), Tail::Button(tr!("Open")));
        if rows.row(ui, row, (true, true)).row {
            access = Some(Lack::Access);
        }
    } else if l.checked && wanted && lack(&l.needs) == Some(Lack::Speech) {
        rows.gap();
        let row = Row::new(Lead::Mark(Icon::Mic, WARN), tr!("Speech cannot be recognized yet"), tr!("Download the speech model or choose Apple's recognition"), Tail::Button(tr!("Open")));
        if rows.row(ui, row, (true, true)).row {
            access = Some(Lack::Speech);
        }
    } else if l.checked && wanted && !l.needs.planner {
        rows.note_in(ui, tr!("Nobody thinks for Figaro yet: choose one under AI providers."), WARN);
    } else if on && *open {
        let key = if sample { crate::ear::HoldKey::LEFT_ALT } else { crate::ear::load_key().key };
        let mut t = trf!("Hold {}, say a command and let go. Esc stops it.", key.name());
        if let Some(s) = &l.spend {
            t = trf!("{} Last task: {}.", t, s.replacen(' ', "\u{a0}", 1));
        }
        rows.note(ui, &t);
    }
    access
}

/// What keeps the voice from working, by the page where it is put right.
#[derive(Clone, Copy, PartialEq, Debug)]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub enum Lack {
    /// A permission of macOS: the page “Access”.
    Access,
    /// Nothing to recognize speech with, a model or Apple's permission: the page “Dictation”.
    Speech,
    /// Nobody to think: the page “AI providers”.
    Thinker,
}

#[cfg(target_os = "macos")]
fn lack(n: &home::Needs) -> Option<Lack> {
    match () {
        _ if !(n.accessibility && n.screen && n.microphone) => Some(Lack::Access),
        _ if !n.speech => Some(Lack::Speech),
        _ if !n.planner => Some(Lack::Thinker),
        _ => None,
    }
}

/// Turns the voice on, as it was chosen in the set-up. Gives what is still missing for it.
#[cfg(target_os = "macos")]
pub fn enable(shared: &Shared, ui: &Ui) -> Option<Lack> {
    let kept = crate::pilot::want(true).and_then(|()| crate::setup::Setup { done: true, voice: true, ..crate::setup::Setup::load() }.save());
    let mut needs = shared.lock().unwrap().needs;
    shared.lock().unwrap().error = kept.err();
    let asked = ask_here(&mut needs);
    shared.lock().unwrap().needs = needs;
    match lack(&needs) {
        None => {
            turn(shared, true, ui);
            None
        }
        Some(_) if asked => None,
        missing => missing,
    }
}

/// Puts right in place what needs no trip to System Settings: speech goes to the recognition that
/// comes with the program, or to Apple's, when the chosen Whisper model is not there, and what macOS has never asked
/// is asked now. True when macOS shows a question: the voice turns on by itself after it.
#[cfg(target_os = "macos")]
fn ask_here(n: &mut home::Needs) -> bool {
    use dictation::mac::{permissions, speech};
    let mut asked = false;
    if !n.speech {
        let mut key = crate::ear::load_key();
        if key.engine == dictation::settings::EngineChoice::Whisper && dictation::engine::quick_hears(key.language.as_deref()) {
            key.engine = dictation::settings::EngineChoice::Quick;
            n.speech = crate::ear::save_key(key).is_ok();
        }
    }
    if !n.speech && speech::authorization() != permissions::Access::Denied {
        // only a missing Whisper model is a choice to change: «Automatic» takes Apple by itself
        // and goes back to Whisper once a model is there
        let mut key = crate::ear::load_key();
        if key.engine == dictation::settings::EngineChoice::Whisper {
            key.engine = dictation::settings::EngineChoice::Apple;
        }
        if crate::ear::save_key(key).is_ok() {
            if speech::authorization() == permissions::Access::NotAsked {
                asked |= speech::ask_authorization().is_ok();
            }
            n.speech = crate::ear::engine_problem(&crate::ear::load_key()).is_none();
        }
    }
    if !n.microphone && permissions::microphone() == permissions::Access::NotAsked {
        asked |= permissions::ask_microphone().is_ok();
    }
    asked
}

#[cfg(target_os = "macos")]
fn turn(shared: &Shared, on: bool, ui: &Ui) {
    let ctx = ui.ctx().clone();
    home::switch(shared, on, move || ctx.request_repaint());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a_step(cmd: &str, status: &str, code: &str, checks: &[(&str, &str)]) -> Step {
        Step { cmd: cmd.into(), status: Some(status.into()), code: Some(code.to_string()).filter(|c| !c.is_empty()),
            checks: checks.iter().map(|(k, v)| (k.to_string(), v.to_string(), String::new())).collect(), ..Default::default() }
    }

    fn ended(ok: bool, stopped: bool, steps: Vec<Step>) -> Told {
        Told { end: Some((ok, String::new(), false)), stopped, steps, ..Default::default() }
    }

    #[test]
    fn a_step_put_right_does_not_ask_for_attention() {
        let refused = a_step("click 10,10", "skipped", "stale_context", &[("target", "contradicted")]);
        let missed = a_step("click 10,10", "failed", "expect_failed", &[("expect", "contradicted")]);
        let well = a_step("click 12,10", "succeeded", "", &[("target", "confirmed"), ("screen_change", "confirmed")]);
        for first in [refused.clone(), missed] {
            let t = ended(true, false, vec![first, well.clone()]);
            assert!(!Entry::Told(&t).matches(Filter::Attention) && Entry::Told(&t).matches(Filter::Completed));
            assert_eq!(told_ending(&t, Color32::GRAY).1, GOOD);
        }
        assert!(uncertain(&[well.clone(), refused]), "nothing came after it");
        // it may have been sent: other steps do not settle that, the same one confirmed does
        let sent = a_step("click 50,50", "failed", "expect_unavailable", &[("expect", "uncertain")]);
        assert!(uncertain(&[sent.clone(), well.clone()]));
        assert!(!uncertain(&[sent, a_step("click 50,50", "succeeded", "", &[("expect", "confirmed")])]));
        // checked before the press, it says nothing of the result
        assert!(!uncertain(&[a_step("click 1,1", "succeeded", "", &[("target", "uncertain"), ("expect", "confirmed")])]));
    }

    #[test]
    fn a_failure_and_a_stop_keep_their_names() {
        let doubt = a_step("click 10,10", "failed", "expect_failed", &[("expect", "contradicted")]);
        lang::with(false, || {
            assert_eq!(told_ending(&ended(false, false, vec![doubt.clone()]), Color32::GRAY).2, "did not work");
            assert_eq!(told_ending(&ended(false, true, vec![doubt.clone()]), Color32::GRAY).2, "stopped");
            assert_eq!(told_ending(&ended(true, false, vec![doubt.clone()]), Color32::GRAY).2, "needs review");
            assert!(super::doubt(true, false, &[doubt]).contains("not every result"));
        });
        // done by its own word only: not in green
        assert_eq!(told_ending(&ended(true, false, vec![a_step("key a", "succeeded", "", &[])]), Color32::GRAY).1, Color32::GRAY);
    }

    #[test]
    fn a_check_before_the_press_is_not_told_as_a_result() {
        lang::with(false, || {
            assert_eq!(check_words("target", "contradicted"), "Control under the pointer: another one, nothing was pressed");
            assert_eq!(check_words("readiness", "contradicted"), "Waiting before the step: it did not come, nothing was pressed");
            assert_eq!(check_words("expect", "contradicted"), "Result check: expected result not observed");
        });
    }

    #[test]
    fn uncertain_success_needs_attention_instead_of_counting_as_complete() {
        let mut t = Told { end: Some((true, "The planner reported completion.".into(), false)),
            steps: vec![Step { status: Some("succeeded".into()), checks: vec![("text_value".into(), "uncertain".into(), String::new())], ..Default::default() }],
            ..Default::default() };
        assert!(Entry::Told(&t).matches(Filter::Attention));
        assert!(!Entry::Told(&t).matches(Filter::Completed));
        t.steps[0].checks[0].1 = "confirmed".into();
        assert!(!Entry::Told(&t).matches(Filter::Attention));
        assert!(Entry::Told(&t).matches(Filter::Completed));
        t.end = None;
        assert!(!Entry::Told(&t).matches(Filter::Completed), "an active task is not completed");
        t.end = Some((false, "Stopped".into(), true));
        assert!(Entry::Told(&t).matches(Filter::Attention));
    }
}
