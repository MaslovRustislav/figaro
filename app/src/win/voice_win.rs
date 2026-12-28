//! “Dictation” on Windows: the key to hold, whether there is a microphone, and what turns
//! speech into text: the recognition that comes with Figaro, a Whisper model downloaded here, or
//! the service set by the person.
use super::art::Icon;
use super::kit::{Lead, Row, Rows, Tail};
use super::look::{GOOD, WARN};
use super::models::{Asked, Models};
use crate::ear::{self, HoldKey};
use crate::holdkey::Capture;
use crate::voice::choice::{self, Choices};
use crate::voice::Recognizer;
use crate::{tr, trf};
use dictation::models::{Model, MODELS};
use eframe::egui::{Context, Ui};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub struct Page {
    key: HoldKey,
    error: Option<String>,
    /// The person presses the keys to hold now.
    taking: Option<Capture>,
    /// Why those pressed last cannot be held.
    refused: Option<&'static str>,
    /// Why the microphone cannot be used; None outside: not looked at yet.
    mic: Arc<Mutex<Option<Option<String>>>>,
    looking: bool,
    pub models: Models,
    /// What could recognize speech and what does, as it was when the page was opened or changed.
    choices: Choices,
    /// Why a choice was not kept.
    unkept: Option<String>,
    shown: bool,
    sample: bool,
    /// The language spoken, as far as is known.
    speech: String,
}

impl Page {
    pub fn new() -> Page {
        ear::use_ear_folder();
        Page { key: ear::load_key(), error: None, taking: None, refused: None, mic: Default::default(), looking: false, models: Default::default(), choices: choice::now(), unkept: None, shown: false, sample: false, speech: choice::first_language() }
    }

    pub fn demo(what: &str) -> Page {
        let model = |id: &str| Some(Recognizer::Model(PathBuf::from(dictation::models::model(id).file)));
        let (here, used, service): (&'static [&'static str], _, _) = match what {
            "voice" => (&[], Some(Recognizer::Quick(vec!["en"])), None),
            "voice-delete" => (&["base", "small"], model("small"), None),
            "voice-service" => (&["base"], Some(Recognizer::Service), Some("api.example.com".to_string())),
            _ => (&[], None, None),
        };
        let choices = Choices { used, service, ..Default::default() };
        Page { key: HoldKey::RIGHT_ALT, taking: (what == "voice-key").then(Default::default), mic: Arc::new(Mutex::new(Some(None))), looking: true, models: Models::demo(what, here), choices, sample: true, speech: "en".into(), ..Page::new() }
    }

    /// Another part of the window, or the person's own hand, may have changed it.
    pub fn reload(&mut self) {
        (self.key, self.choices, self.speech) = (ear::load_key(), choice::now(), choice::first_language());
    }

    /// With every frame, whatever page is open.
    pub fn tick(&mut self, ctx: &Context, shown: bool) {
        if self.sample {
            return;
        }
        if let Some(m) = self.models.tick(ctx) {
            self.keep(choice::downloaded(m));
        }
        if !std::mem::replace(&mut self.shown, shown) && shown {
            self.reload();
        }
        if !shown {
            self.taking = None;
        }
        let Some(c) = &mut self.taking else { return };
        ear::choosing();
        if let Some(codes) = c.look(ctx.input(|i| i.focused)) {
            match HoldKey::pressed(&codes, true) {
                Ok(k) => {
                    (self.key, self.taking) = (k, None);
                    self.error = ear::save_key(k).err();
                }
                Err(why) => self.refused = Some(why),
            }
        }
        ctx.request_repaint_after(Duration::from_millis(30));
    }

    fn keep(&mut self, kept: Result<(), String>) {
        self.unkept = kept.err();
        self.choices = choice::now();
    }

    pub fn show(&mut self, ui: &mut Ui, rows: &mut Rows) {
        if !std::mem::replace(&mut self.looking, true) {
            let (mic, ctx) = (Arc::downgrade(&self.mic), ui.ctx().clone());
            std::thread::spawn(move || {
                while let Some(mic) = mic.upgrade() {
                    let now = Some(crate::voice::microphone_problem());
                    if std::mem::replace(&mut *mic.lock().unwrap(), now.clone()) != now {
                        ctx.request_repaint();
                    }
                    drop(mic);
                    std::thread::sleep(Duration::from_secs(3));
                }
            });
        }
        rows.caption(ui, tr!("The key you speak with"));
        let how = match &self.taking {
            Some(c) if !c.down().is_empty() => crate::holdkey::words(c.seen(), true),
            Some(_) => tr!("Press the keys you will hold: one or several together").into(),
            None => trf!("Hold {}, say the command and let go", self.key.name()),
        };
        let name = self.key.title();
        let word = if self.taking.is_some() { tr!("Cancel") } else { tr!("Choose others") };
        if rows.row(ui, Row::new(Lead::Icon(Icon::Mic), &name, &how, Tail::Button(word)), (true, true)).row {
            (self.taking, self.refused) = (self.taking.is_none().then(Default::default), None);
        }
        if let Some(why) = self.refused {
            rows.note_in(ui, why, WARN);
        }
        if let Some(e) = &self.error {
            rows.note_in(ui, &trf!("Not saved: {}", e), rows.look.red);
        } else if std::env::var_os("FIGARO_EAR_KEY").is_some() {
            rows.note_in(ui, tr!("FIGARO_EAR_KEY is set in the environment and wins over this choice."), WARN);
        } else {
            rows.note(ui, tr!("A short press and shortcuts such as Ctrl+C do not count. Esc cancels. Windows does not see the Fn key."));
        }

        rows.caption(ui, tr!("Microphone"));
        let mic = self.mic.lock().unwrap().clone();
        let (ink, note) = match &mic {
            None => (rows.look.gray, tr!("Checking…").to_string()),
            Some(None) => (GOOD, tr!("It is there, and Windows lets it be used").into()),
            Some(Some(problem)) => (WARN, problem.clone()),
        };
        let row = Row::new(Lead::Mark(Icon::Mic, ink), tr!("Microphone"), &note, Tail::Button(tr!("Windows settings")));
        if rows.row(ui, row, (true, true)).row {
            let _ = std::process::Command::new("explorer.exe").arg("ms-settings:privacy-microphone").spawn();
        }

        self.recognizers(ui, rows);
        rows.note(ui, tr!("Without a microphone or speech recognition, type the command on the page Workspace or in the panel by the clock."));
    }

    fn recognizers(&mut self, ui: &Ui, rows: &mut Rows) {
        rows.caption(ui, tr!("What turns speech into text"));
        let Choices { used, others, service, no_whisper } = &self.choices;
        let used_file = match used {
            Some(Recognizer::Model(file)) => Some(file.as_path()),
            _ => None,
        };
        let tail = |on: bool| if on { Tail::Used(tr!("In use")) } else { Tail::Button(tr!("Choose")) };
        let deaf = used.is_none();
        let mut kept: Option<Result<(), String>> = None;
        let mut first = true;

        let quick = self.models.quick_here(&self.speech);
        if let Some(why) = no_whisper.filter(|_| deaf && !quick) {
            rows.row(ui, Row::new(Lead::Mark(Icon::Mic, WARN), tr!("Speech recognition"), why, Tail::None), (true, true));
            return;
        }
        if deaf {
            let (title, note) = if self.models.fetch.is_some() {
                (tr!("The speech model is on its way"), tr!("Once it is here, hold the key and speak. Until then the window stays open"))
            } else {
                (tr!("Nothing recognizes speech yet"), tr!("Download a model once: after that no key and no internet are needed"))
            };
            rows.row(ui, Row::new(Lead::Mark(Icon::Globe, WARN), title, note, Tail::None), (true, false));
            first = false;
        }
        if quick {
            let last = service.is_none() && no_whisper.is_some();
            if self.models.quick(ui, rows, matches!(used, Some(Recognizer::Quick(_))), &self.speech, (first, last)) {
                kept = Some(choice::use_quick());
            }
            first = false;
        }
        if let Some(host) = service {
            let on = *used == Some(Recognizer::Service);
            let last = no_whisper.is_some();
            let note = trf!("The sound of your commands goes to {}", host);
            if rows.row(ui, Row::new(Lead::Icon(Icon::Globe), tr!("Speech service"), &note, tail(on)), (first, last)).row {
                kept = Some(choice::use_service());
            }
            first = false;
        }
        if no_whisper.is_none() {
            for file in others {
                let name = file.file_name().unwrap_or_default().to_string_lossy();
                let on = used_file == Some(file.as_path());
                if rows.row(ui, Row::new(Lead::Icon(Icon::Mic), &name, tr!("A model of your own"), tail(on)), (first, false)).row {
                    kept = Some(choice::use_model(file));
                }
                first = false;
            }
            let id = used_file.and_then(known).map(|m| m.id);
            match self.models.show(ui, rows, id, deaf && !quick, (first, true)) {
                Some(Asked::Use(m)) => kept = m.installed().map(|file| choice::use_model(&file)),
                Some(Asked::Delete(m)) => {
                    self.models.error = choice::delete(m).err().map(|e| trf!("Not deleted: {}", e));
                    kept = Some(Ok(()));
                }
                None => {}
            }
            rows.note(ui, tr!("With a model, speech is recognized on this computer and the sound goes nowhere. The quick one answers at once; the larger the Whisper model, the fewer words it mistakes and the later it answers."));
        }
        if let Some(kept) = kept.filter(|_| !self.sample) {
            self.keep(kept);
        }
        if let Some(e) = &self.models.error {
            rows.note_in(ui, e, rows.look.red);
        }
        if let Some(e) = &self.unkept {
            rows.note_in(ui, &trf!("Not saved: {}", e), rows.look.red);
        }
    }
}

/// The model of ours this file is.
fn known(file: &Path) -> Option<&'static Model> {
    MODELS.iter().find(|m| file.file_name().is_some_and(|n| n == m.file))
}
