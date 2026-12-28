//! The voice as the window sees it. Opening the app is all it takes: once macOS has given
//! what is needed, the ear and the pilot start by themselves.

use crate::tr;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Needs {
    pub accessibility: bool,
    pub screen: bool,
    pub microphone: bool,
    pub speech: bool,
    pub planner: bool,
}

impl Needs {
    pub fn met(&self) -> bool {
        self.accessibility && self.screen && self.microphone && self.speech && self.planner
    }
}

/// The voice as the window knows it, kept current by a thread: none of the
/// checks may hold up a frame.
#[derive(Clone, Debug, Default)]
pub struct Live {
    pub checked: bool,
    pub needs: Needs,
    pub ear: bool,
    pub pilot: bool,
    pub words: Option<String>,
    /// The last task: time, planner calls, tokens.
    pub spend: Option<String>,
    /// Being turned on or off right now.
    pub busy: bool,
    /// Turned on in this run and not off since: if the ear or the pilot goes away (the
    /// watchdog ended it), it is started again.
    pub wanted: bool,
    pub error: Option<String>,
}

pub type Shared = Arc<Mutex<Live>>;

/// Screen Recording as a fresh process sees it: macOS tells a running one the
/// answer it had at its start.
pub fn screen_now() -> bool {
    if crate::desktop::permissions().screen {
        return true;
    }
    let Ok(exe) = std::env::current_exe() else { return false };
    let Ok(out) = Command::new(exe).arg("--check-permissions").output() else { return false };
    serde_json::from_slice::<serde_json::Value>(&out.stdout).ok().and_then(|v| v.get("screen")?.as_bool()).unwrap_or(false)
}

fn turn_on() -> Result<(), String> {
    // an ear left from another build would not know what this window expects
    // and one started for typed commands only does not hold the key
    if crate::ear::status().is_some_and(|s| s.get("build").and_then(|b| b.as_u64()) != Some(crate::ear::build()) || s["voice"] == false) {
        crate::pilot::stop();
        crate::ear::stop();
        std::thread::sleep(Duration::from_millis(400));
    }
    crate::ear::start()?;
    if crate::pilot::wanted() {
        crate::pilot::start()?;
    }
    Ok(())
}

pub fn turn_off() {
    crate::pilot::stop();
    crate::ear::stop();
}

/// Turns the voice on or off on a thread; the result shows up in `live`.
pub fn switch(live: &Shared, on: bool, wake: impl Fn() + Send + 'static) {
    let live = live.clone();
    {
        let mut l = live.lock().unwrap();
        l.busy = true;
        l.wanted = on;
    }
    std::thread::spawn(move || {
        let r = if on {
            turn_on()
        } else {
            turn_off();
            Ok(())
        };
        let mut l = live.lock().unwrap();
        l.busy = false;
        l.error = r.err();
        l.ear = crate::ear::hears();
        l.pilot = crate::pilot::is_running();
        drop(l);
        wake();
    });
}

/// Keeps `live` current, and turns the voice on once when everything is there.
pub fn watch(live: Shared, wake: impl Fn() + Send + Clone + 'static) {
    std::thread::spawn(move || {
        let mut started = false;
        let mut typing = false;
        let mut screen = false;
        let mut screen_asked: Option<Instant> = None;
        let mut planner = None;
        let mut revived: Option<Instant> = None;
        loop {
            if !screen && screen_asked.is_none_or(|t| t.elapsed() > Duration::from_secs(3)) {
                screen = screen_now();
                crate::allow::screen_seen(screen);
                screen_asked = Some(Instant::now());
            }
            let thinker = crate::brain::Brain::load().planner;
            planner = planner.filter(|t| *t == thinker).or_else(|| planner_ready(thinker).then_some(thinker));
            let needs = Needs {
                accessibility: crate::desktop::permissions().accessibility,
                screen,
                microphone: crate::permhelper::microphone_status() == "granted",
                speech: crate::ear::engine_problem(&crate::ear::load_key()).is_none(),
                planner: planner.is_some(),
            };
            let ear = crate::ear::hears();
            let pilot = crate::pilot::is_running();
            let words = if pilot { crate::pilot::last_words() } else { None };
            let spend = crate::pilot::last_spend();
            let (start, type_only) = {
                let mut l = live.lock().unwrap();
                (l.checked, l.needs, l.ear, l.pilot, l.words, l.spend) = (true, needs, ear, pilot, words, spend);
                let s = crate::setup::Setup::load();
                let start = needs.met() && s.done && s.voice && !started && !l.busy;
                // no voice wanted or no microphone: the face to type to is there all the same
                let can_work = needs.accessibility && needs.screen && needs.planner;
                (start, cfg!(target_os = "macos") && can_work && s.done && !start && !started && !typing && !l.busy)
            };
            if type_only {
                typing = true;
                if let Err(e) = crate::ear::start_for_typing() {
                    eprintln!("ear: {}", e);
                }
            }
            // the voice was on and a part of it went away: start it again, not too often
            let gone = {
                let l = live.lock().unwrap();
                l.wanted && !l.busy && (!ear || (crate::pilot::wanted() && !pilot))
            };
            let revive = gone && revived.is_none_or(|t| t.elapsed() > Duration::from_secs(30));
            if start || revive {
                if revive {
                    eprintln!("voice: the ear or the pilot went away; starting it again");
                    revived = Some(Instant::now());
                }
                started = true;
                switch(&live, true, wake.clone());
            }
            wake();
            std::thread::sleep(Duration::from_secs(1));
        }
    });
}

/// Is the one who plans installed here?
fn planner_ready(t: crate::brain::Thinker) -> bool {
    // Ollama is a server, not a program to find: whether it answers is checked under “Who thinks”
    t == crate::brain::Thinker::Ollama || crate::cli::find_tool(t.name()).is_some()
}

/// A made-up state for the window's snapshot.
pub fn demo(missing: bool) -> Live {
    let ok = !missing;
    Live {
        checked: true,
        needs: Needs { accessibility: true, screen: ok, microphone: ok, speech: ok, planner: true },
        ear: true,
        pilot: true,
        words: ok.then(|| tr!("Waiting for a command.").into()),
        spend: ok.then(|| tr!("16 s, model calls: 4, less than 0.1% of the week").into()),
        ..Default::default()
    }
}
