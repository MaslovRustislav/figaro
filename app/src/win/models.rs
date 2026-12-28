//! The rows of the speech models on the page “Dictation” of both systems, Whisper's and those of the
//! recognition that comes with Figaro: download with its
//! progress, cancel, choose, delete.
use super::art::Icon;
use super::fetch::Fetch;
use super::kit::{Lead, Row, Rows, Tail};
use crate::{tr, trf};
use dictation::models::{Model, DEFAULT_MODEL, MODELS};
use dictation::quick;
use eframe::egui::{Context, Ui};
use std::time::Duration;

#[derive(Default)]
pub struct Models {
    pub fetch: Option<Fetch>,
    /// The model whose deletion waits for a second press.
    deleting: Option<&'static str>,
    pub error: Option<String>,
    /// For a picture: those that are there.
    sample: Option<&'static [&'static str]>,
}

fn language(code: &str) -> &'static str {
    lang::Lang::ALL.into_iter().find(|l| l.code() == code).map_or("", lang::Lang::name)
}

/// What the person asked of a model that is here.
pub enum Asked {
    Use(&'static Model),
    Delete(&'static Model),
}

impl Models {
    pub fn demo(what: &str, here: &'static [&'static str]) -> Models {
        Models { fetch: (what == "voice-load").then(|| Fetch::demo(0.43)), deleting: (what == "voice-delete").then_some("base"), error: None, sample: Some(here) }
    }

    pub fn here(&self, m: &Model) -> bool {
        self.sample.map_or_else(|| m.installed().is_some(), |s| s.contains(&m.id))
    }

    /// With every frame, whatever page is open. A model that has just come.
    pub fn tick(&mut self, ctx: &Context) -> Option<&'static Model> {
        if self.sample.is_some() {
            return None;
        }
        let f = self.fetch.as_ref()?;
        let Some(r) = f.over() else {
            ctx.request_repaint_after(Duration::from_millis(250));
            return None;
        };
        let model = f.model;
        self.fetch = None;
        match r {
            Ok(came) => came.then_some(model),
            Err(e) => {
                self.error = Some(trf!("The model did not download: {}", e));
                None
            }
        }
    }

    /// The recognition that comes with Figaro, for speech in the language `code`. True: the person
    /// chose it. None is drawn when there is no model of that language.
    pub fn quick(&mut self, ui: &Ui, rows: &mut Rows, used: bool, code: &str, place: (bool, bool)) -> bool {
        let title = tr!("Quick (TinyASR)");
        let lacking = if self.sample.is_some() { None } else { quick::to_download(code) };
        let Some(m) = lacking else {
            let note = if quick::PACKS[0].langs.contains(&code) { tr!("Comes with Figaro: English and Russian").into() } else { language(code).to_string() };
            let tail = if used { Tail::Used(tr!("In use")) } else { Tail::Button(tr!("Choose")) };
            return rows.row(ui, Row::new(Lead::Icon(Icon::Mic), title, &note, tail), place).row;
        };
        let mb = m.bytes / 1_000_000;
        let going = self.fetch.as_ref().filter(|f| f.model.id == m.id).map(Fetch::part);
        let (note, tail) = match going {
            Some(part) => (trf!("Downloading: {}% of {} MB", (part * 100.0) as u32, mb), Tail::Going(tr!("Cancel"), part)),
            None => (trf!("{} · {} MB", language(code), mb), if self.fetch.is_some() { Tail::None } else { Tail::Button(tr!("Download")) }),
        };
        if rows.row(ui, Row::new(Lead::Icon(Icon::Mic), title, &note, tail), place).row {
            self.error = None;
            match &self.fetch {
                Some(f) if going.is_some() => f.cancel(),
                Some(_) => {}
                None => self.fetch = Some(Fetch::start(m, ui.ctx())),
            }
        }
        false
    }

    /// Whether that row is there.
    pub fn quick_here(&self, code: &str) -> bool {
        self.sample.is_some() || quick::here() && quick::speaks(code)
    }

    /// `used`: the model that recognizes speech now. `offer`: nothing does, so the download
    /// that suits most computers stands out. `place`: whether the rows begin and end the card.
    pub fn show(&mut self, ui: &Ui, rows: &mut Rows, used: Option<&str>, offer: bool, place: (bool, bool)) -> Option<Asked> {
        let choose = tr!("Choose");
        let mut press: Option<(&'static Model, bool)> = None;
        for (k, m) in MODELS.iter().enumerate() {
            let (here, used) = (self.here(m), used == Some(m.id));
            let mb = m.bytes / 1_000_000;
            let mut note = trf!("Whisper · {} MB", mb);
            let going = self.fetch.as_ref().filter(|f| f.model.id == m.id).map(Fetch::part);
            let trash = Some((Icon::Trash, tr!("Delete")));
            let (tail, extra) = match going {
                Some(part) => {
                    note = trf!("Downloading: {}% of {} MB", (part * 100.0) as u32, mb);
                    (Tail::Going(tr!("Cancel"), part), None)
                }
                _ if self.deleting == Some(m.id) => {
                    note = tr!("Delete it from the disk? It can be downloaded again").into();
                    (Tail::Button(tr!("Delete")), Some((Icon::Close, tr!("Keep"))))
                }
                // on the Mac Apple's recognition is chosen first; Windows may have nothing else to choose
                _ if here && used => (Tail::Used(tr!("In use")), trash.filter(|_| cfg!(target_os = "windows"))),
                _ if here => (Tail::Button(choose), trash),
                _ if self.fetch.is_some() => (Tail::None, None),
                _ if offer && m.id == DEFAULT_MODEL => (Tail::Main(tr!("Download")), None),
                _ => (Tail::Button(tr!("Download")), None),
            };
            let at = (place.0 && k == 0, place.1 && k + 1 == MODELS.len());
            let pressed = rows.row(ui, Row::new(Lead::Icon(Icon::Mic), &m.title.to_string(), &note, tail).extra(extra), at);
            if pressed.row || pressed.extra {
                press = Some((m, pressed.extra));
            }
        }
        press.and_then(|(m, extra)| self.pressed(m, extra, ui.ctx()))
    }

    fn pressed(&mut self, m: &'static Model, extra: bool, ctx: &Context) -> Option<Asked> {
        if self.sample.is_some() {
            return None;
        }
        self.error = None;
        let deleting = self.deleting.take() == Some(m.id);
        if extra {
            self.deleting = (!deleting).then_some(m.id);
        } else if deleting {
            return Some(Asked::Delete(m));
        } else if let Some(f) = self.fetch.as_ref().filter(|f| f.model.id == m.id) {
            f.cancel();
        } else if self.here(m) {
            return Some(Asked::Use(m));
        } else {
            self.fetch = Some(Fetch::start(m, ctx));
        }
        None
    }
}
