//! “Dictation”: the key, how it is pressed, and what turns speech into text. What is chosen
//! is kept on a thread: the ear starts again with it, and the window does not wait.
use super::access;
use super::art::Icon;
use super::kit::{choices, Lead, Row, Rows, Tail};
use super::look::WARN;
use super::models::{Asked, Models};
use crate::ear::{self, EarKey, HoldKey};
use crate::holdkey::Capture;
use crate::{tr, trf};
use dictation::gesture::Mode;
use dictation::models::{self, Model, MODELS};
use dictation::quick;
use dictation::settings::EngineChoice;
use eframe::egui::{Context, Ui};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// What is to be kept next, and whether a thread is at it.
#[derive(Default)]
struct Keeper {
    due: Option<EarKey>,
    busy: bool,
    failed: Option<String>,
}

pub struct Page {
    key: EarKey,
    keeper: Arc<Mutex<Keeper>>,
    pub models: Models,
    /// The words were edited and not kept yet.
    edited: bool,
    /// What is said is carried out.
    act: bool,
    error: Option<String>,
    /// The person presses the keys to hold now.
    taking: Option<Capture>,
    /// Why those pressed last cannot be held.
    refused: Option<&'static str>,
    sample: bool,
    /// The language spoken, as far as is known, and whether the recognition that comes with Figaro
    /// can hear it. Kept: asking the system in every frame would be too often.
    speech: (String, bool),
}

#[derive(Clone, Copy, PartialEq)]
enum Used {
    /// The one that comes with Figaro.
    Quick,
    Apple,
    Whisper(&'static str),
}

/// What recognizes speech now. `quick`: the recognition that comes with Figaro can hear this person.
fn in_use(k: &EarKey, here: impl Fn(&Model) -> bool, quick: bool) -> Used {
    match k.engine {
        EngineChoice::Quick => Used::Quick,
        EngineChoice::Apple => Used::Apple,
        EngineChoice::Whisper => Used::Whisper(models::model(&k.model).id),
        // as `dictation::engine::plan` chooses
        EngineChoice::Automatic => MODELS.last().filter(|m| here(m)).map_or(if quick { Used::Quick } else { Used::Apple }, |m| Used::Whisper(m.id)),
    }
}

fn speech(k: &EarKey) -> (String, bool) {
    let language = k.language.as_deref();
    (dictation::engine::first_language(language), dictation::engine::quick_hears(language))
}

fn mode_words(m: Mode) -> (&'static str, &'static str) {
    match m {
        Mode::HoldOrDoubleTap => (tr!("Hold or double press"), tr!("Hold the key while you speak. Or press it twice, speak, and press once more")),
        Mode::Hold => (tr!("Hold"), tr!("Hold the key while you speak, and let go")),
        Mode::Tap => (tr!("Press"), tr!("Press, speak, and press once more")),
        Mode::DoubleTap => (tr!("Double press"), tr!("Press twice, speak, and press once more")),
    }
}

/// A running ear starts again with the new key, and the pilot, which ends with it, after it.
fn save(key: EarKey) -> Result<(), String> {
    let both = ear::is_running() && crate::pilot::is_running();
    ear::save_key(key)?;
    if both {
        crate::pilot::stop();
        std::thread::sleep(Duration::from_millis(200));
        crate::pilot::start()?;
    }
    Ok(())
}

impl Page {
    pub fn new() -> Page {
        ear::use_ear_folder();
        let key = ear::load_key();
        Page { speech: speech(&key), key, keeper: Default::default(), models: Default::default(), edited: false, act: crate::pilot::wanted(), error: None, taking: None, refused: None, sample: false }
    }

    pub fn demo(what: &str) -> Page {
        let key = EarKey { key: HoldKey::LEFT_ALT, mode: Mode::default(), engine: if what == "voice" { EngineChoice::Quick } else { EngineChoice::Whisper }, model: "small".into(), language: None, words: "Figaro, Keynote, Anna Petrova".into() };
        Page { key, taking: (what == "voice-key").then(Default::default), models: Models::demo(what, &["base", "small"]), act: true, sample: true, speech: ("en".into(), true), ..Page::new() }
    }

    /// Another part of the window may have changed it.
    pub fn reload(&mut self) {
        (self.key, self.act) = (ear::load_key(), crate::pilot::wanted());
        self.speech = speech(&self.key);
    }

    /// With every frame, whatever page is open.
    pub fn tick(&mut self, ctx: &Context, shown: bool) {
        if !shown && self.edited {
            self.keep();
        }
        if let Some(m) = self.models.tick(ctx) {
            self.speech = speech(&self.key);
            self.choose(if quick::is_ours(m) { Used::Quick } else { Used::Whisper(m.id) });
        }
        if self.sample {
            return;
        }
        if !shown {
            self.taking = None;
        }
        let Some(c) = &mut self.taking else { return };
        if let Some(codes) = c.look(ctx.input(|i| i.focused)) {
            match HoldKey::pressed(&codes, false) {
                Ok(k) => {
                    (self.key.key, self.taking) = (k, None);
                    self.keep();
                }
                Err(why) => self.refused = Some(why),
            }
        }
        ctx.request_repaint_after(Duration::from_millis(30));
    }

    fn choose(&mut self, what: Used) {
        match what {
            Used::Quick => self.key.engine = EngineChoice::Quick,
            Used::Apple => self.key.engine = EngineChoice::Apple,
            Used::Whisper(id) => (self.key.engine, self.key.model) = (EngineChoice::Whisper, id.into()),
        }
        self.keep();
    }

    /// Keeps what is chosen; a running ear and the pilot start again with it.
    pub fn keep(&mut self) {
        self.edited = false;
        if self.sample {
            return;
        }
        let mut k = self.keeper.lock().unwrap();
        (k.due, k.failed) = (Some(self.key.clone()), None);
        if std::mem::replace(&mut k.busy, true) {
            return;
        }
        let keeper = self.keeper.clone();
        std::thread::spawn(move || loop {
            let key = {
                let mut k = keeper.lock().unwrap();
                let Some(key) = k.due.take() else {
                    k.busy = false;
                    return;
                };
                key
            };
            let kept = save(key);
            keeper.lock().unwrap().failed = kept.err();
        });
    }

    /// As the window closes: a thread would not live to do it.
    pub fn keep_now(&mut self) {
        if std::mem::take(&mut self.edited) && !self.sample {
            if let Err(e) = save(self.key.clone()) {
                eprintln!("dictation: {e}");
            }
        }
    }

    pub fn show(&mut self, ui: &mut Ui, rows: &mut Rows, thinker: &str) {
        rows.caption(ui, tr!("The key you speak with"));
        let how = match &self.taking {
            Some(c) if !c.down().is_empty() => crate::holdkey::words(c.seen(), false),
            Some(_) => tr!("Press the keys you will hold: one or several together").into(),
            None => tr!("Choose one that no other program uses").into(),
        };
        let name = self.key.key.title();
        let word = if self.taking.is_some() { tr!("Cancel") } else { tr!("Choose others") };
        if rows.row(ui, Row::new(Lead::Icon(Icon::Mic), &name, &how, Tail::Button(word)), (true, false)).row {
            (self.taking, self.refused) = (self.taking.is_none().then(Default::default), None);
        }
        let (name, how) = mode_words(self.key.mode);
        let names = Mode::ALL.map(|m| mode_words(m).0.to_string());
        let at = Mode::ALL.iter().position(|m| *m == self.key.mode);
        let pressed = rows.row(ui, Row::new(Lead::Icon(Icon::Clock), tr!("How to press"), how, Tail::Pick(name)), (false, true));
        if let Some(k) = choices(&pressed, &rows.look, &names, at) {
            self.key.mode = Mode::ALL[k];
            self.keep();
        }
        if let Some(why) = self.refused {
            rows.note_in(ui, why, WARN);
        }

        self.engines(ui, rows);

        rows.caption(ui, tr!("What it hears"));
        let languages: Vec<Option<&str>> = std::iter::once(None).chain(lang::Lang::ALL.map(|l| Some(l.locale()))).collect();
        let used = in_use(&self.key, |m| self.models.here(m), self.speech.1);
        let apple = used == Used::Apple;
        let first = if apple { tr!("As in the program") } else { tr!("By the sound") };
        let names: Vec<String> = std::iter::once(first).chain(lang::Lang::ALL.map(lang::Lang::name)).map(String::from).collect();
        let at = languages.iter().position(|l| *l == self.key.language.as_deref());
        let note = match used {
            Used::Apple => tr!("Apple understands one language at a time"),
            Used::Quick => tr!("It tells apart the languages of the program and of your Mac"),
            Used::Whisper(_) => tr!("Whisper tells the language by the sound"),
        };
        let value = at.map_or_else(|| self.key.language.clone().unwrap_or_default(), |k| names[k].clone());
        let pressed = rows.row(ui, Row::new(Lead::Icon(Icon::Globe), tr!("Language you speak"), note, Tail::Pick(&value)), (true, false));
        if let Some(k) = choices(&pressed, &rows.look, &names, at) {
            self.key.language = languages[k].map(String::from);
            if !self.sample {
                self.speech = speech(&self.key);
            }
            self.keep();
        }
        let before = self.key.words.clone();
        let left = rows.field(ui, tr!("Names and rare words"), tr!("Through commas: Keynote, Anna Petrova"), &mut self.key.words, false, (false, true));
        self.edited |= self.key.words != before;
        if left && self.edited {
            self.keep();
        }
        rows.note(ui, tr!("With these words it will not mistake a name for a similar word."));

        rows.gap();
        let note = trf!("Off: the words are recognized, but {} does not act on them", thinker);
        if rows.row(ui, Row::new(Lead::Icon(Icon::Play), tr!("Carry out what I say"), &note, Tail::Switch(self.act)), (true, true)).row {
            self.carry_out(!self.act);
        }
    }

    fn engines(&mut self, ui: &Ui, rows: &mut Rows) {
        rows.caption(ui, tr!("What turns speech into text"));
        let used = in_use(&self.key, |m| self.models.here(m), self.speech.1);
        let quick = self.models.quick_here(&self.speech.0);
        if quick && self.models.quick(ui, rows, used == Used::Quick, &self.speech.0, (true, false)) {
            self.choose(Used::Quick);
        }
        let tail = if used == Used::Apple { Tail::Used(tr!("In use")) } else { Tail::Button(tr!("Choose")) };
        if rows.row(ui, Row::new(Lead::Icon(Icon::Laptop), "Apple", tr!("Built into macOS, nothing to download"), tail), (!quick, false)).row {
            self.choose(Used::Apple);
        }
        let whisper = if let Used::Whisper(id) = used { Some(id) } else { None };
        match self.models.show(ui, rows, whisper, false, (false, true)) {
            Some(Asked::Use(m)) => self.choose(Used::Whisper(m.id)),
            Some(Asked::Delete(m)) => {
                let gone = m.installed().map_or(Ok(()), std::fs::remove_file);
                self.models.error = gone.err().map(|e| trf!("Not deleted: {}", e));
            }
            None => {}
        }
        rows.note(ui, tr!("Speech is recognized on this Mac, the sound goes nowhere. The larger the model, the more accurate it is."));
        let failed = self.keeper.lock().unwrap().failed.clone();
        if let Some(e) = self.error.as_ref().or(self.models.error.as_ref()).or(failed.as_ref()) {
            rows.note_in(ui, e, rows.look.red);
        }
        if self.sample {
            return;
        }
        if let Some(p) = ear::engine_problem(&self.key).filter(|_| self.models.fetch.is_none()) {
            rows.note_in(ui, &p, WARN);
            if used == Used::Apple {
                rows.gap();
                if rows.row(ui, Row::new(Lead::Icon(Icon::Lock), tr!("Speech Recognition"), tr!("The permission Apple's recognition needs"), Tail::Button(tr!("Allow"))), (true, true)).row {
                    access::ask_speech();
                }
            }
        }
    }

    fn carry_out(&mut self, on: bool) {
        self.act = on;
        if self.sample {
            return;
        }
        self.error = crate::pilot::want(on).err();
        let keeper = self.keeper.clone();
        std::thread::spawn(move || {
            if !on {
                crate::pilot::stop();
            } else if ear::is_running() {
                keeper.lock().unwrap().failed = crate::pilot::start().err();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_one_in_use_is_the_one_that_would_hear() {
        let mut k = EarKey { key: HoldKey::FN, mode: Mode::Hold, engine: EngineChoice::Automatic, model: "small".into(), language: None, words: String::new() };
        assert!(in_use(&k, |_| true, true) == Used::Whisper("turbo"));
        assert!(in_use(&k, |m| m.id == "small", true) == Used::Quick);
        assert!(in_use(&k, |m| m.id == "small", false) == Used::Apple);
        k.engine = EngineChoice::Whisper;
        assert!(in_use(&k, |_| false, true) == Used::Whisper("small"));
        k.engine = EngineChoice::Apple;
        assert!(in_use(&k, |_| true, true) == Used::Apple);
    }
}
