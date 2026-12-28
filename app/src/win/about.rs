//! “About”: the version, the log for when something breaks, and the licences of what is inside.
use super::art::Icon;
use super::kit::{Lead, Row, Rows, Tail};
use crate::{tr, trf};
use crate::report::Choice;
use eframe::egui::Ui;
use std::sync::{Arc, Mutex};

/// A report on its way: None while it goes, then what the site said.
type Sending = Arc<Mutex<Option<Option<Result<String, String>>>>>;

/// A licence, and what is under it.
struct Licence {
    name: &'static str,
    /// None are named where the name itself says what it is of.
    users: Vec<&'static str>,
    text: &'static str,
}

/// Where people write to us.
const MAIL: &str = "hello@figaro.md";

pub struct Page {
    version: Option<String>,
    licences: Vec<Licence>,
    open: Option<usize>,
    /// What became of the last press.
    said: Option<String>,
    sample: bool,
    /// “Send diagnostics” is open.
    report_open: bool,
    report: Choice,
    sending: Sending,
    /// “See what goes” on its way: None while the files are gathered, then why they were not.
    showing: Arc<Mutex<Option<Option<String>>>>,
}

/// The list `scripts/licences.py` writes, taken apart: entries begin with “--- NAME” after an
/// empty line, then may come “Used by:” with a library on each line.
fn read(all: &'static str) -> Vec<Licence> {
    let Some(at) = all.find("\nLICENCES\n") else { return Vec::new() };
    // some texts have lines of the same look inside, but those end with dashes too
    let starts: Vec<usize> = all[at..].match_indices("\n\n--- ").map(|(i, _)| at + i + 6).filter(|i| !all[*i..].lines().next().unwrap_or("").ends_with('-')).collect();
    let ends = starts.iter().skip(1).map(|e| e - 6).chain([all.len()]);
    let entry = |(from, to): (&usize, usize)| {
        let (name, rest) = all[*from..to].split_once('\n')?;
        let (users, text) = match rest.strip_prefix("Used by:\n") {
            Some(r) => r.split_once("\n\n")?,
            None => ("", rest),
        };
        Some(Licence { name, users: users.lines().map(str::trim).collect(), text: text.trim_matches('\n') })
    };
    starts.iter().zip(ends).filter_map(entry).collect()
}

impl Licence {
    fn title(&self) -> String {
        const SHOWN: usize = 3;
        let mut names: Vec<&str> = self.users.iter().filter_map(|u| u.split(' ').next()).collect();
        names.dedup();
        match names.len() {
            0 => self.name.into(),
            n if n > SHOWN => trf!("{} and {} more", names[..SHOWN].join(", "), n - SHOWN),
            _ => names.join(", "),
        }
    }
}

impl Page {
    pub fn new() -> Page {
        Page { version: crate::update::mine(), licences: read(crate::licences::TEXT), open: None, said: None, sample: false, report_open: false, report: Choice::default(), sending: Default::default(), showing: Default::default() }
    }

    pub fn demo() -> Page {
        Page { version: Some("0.4.0".into()), licences: read(crate::licences::TEXT), open: None, said: None, sample: true, report_open: false, report: Choice::default(), sending: Default::default(), showing: Default::default() }
    }

    /// Asked for from the menu bar: what goes is open, so a few words can be added.
    pub fn open_report(&mut self) {
        self.report_open = true;
    }

    pub fn show(&mut self, ui: &mut Ui, rows: &mut Rows) {
        rows.gap();
        self.report(ui, rows);
        if let Some(e) = &self.said {
            rows.note_in(ui, e, rows.look.red);
        }

        rows.gap();
        let version = match &self.version {
            Some(v) => trf!("Version {}", v),
            None => tr!("Your own build").into(),
        };
        rows.row(ui, Row::new(Lead::Icon(Icon::Info), "Figaro", &format!("{} · Apache License 2.0 · © 2026 The Figaro authors", version), Tail::None), (true, false));
        let mail = Row::new(Lead::Icon(Icon::Chats), tr!("Write to us"), MAIL, Tail::Button(tr!("Write")));
        if rows.row(ui, mail, (false, true)).row && !self.sample {
            ui.ctx().open_url(eframe::egui::OpenUrl::new_tab(format!("mailto:{MAIL}?subject=Figaro")));
        }

        rows.caption(ui, tr!("Licences of what is inside"));
        // the notices are only in the whole text
        let whole = Row::new(Lead::Icon(Icon::File), tr!("The whole text"), "", Tail::Button(tr!("Open")));
        if rows.row(ui, whole, (true, true)).row && !self.sample {
            self.said = crate::licences::file().map(|f| super::open(&f.display().to_string())).err().map(|e| e.to_string());
        }
        rows.gap();
        let n = self.licences.len();
        for (k, l) in self.licences.iter().enumerate() {
            let open = self.open == Some(k);
            let title = l.title();
            let note = if l.users.is_empty() { "" } else { l.name };
            let row = Row::new(Lead::Icon(Icon::File), &title, note, Tail::Fold(open));
            let pressed = ui.push_id(k, |ui| rows.row(ui, row, (k == 0, k + 1 == n && !open)).row).inner;
            if open {
                if l.users.len() > 1 {
                    rows.text(ui, &l.users.join(", "), false);
                }
                rows.text(ui, l.text, k + 1 == n);
            }
            if pressed {
                self.open = (!open).then_some(k);
            }
        }
    }

    /// One press sends it; what goes can be opened below, changed and looked through first.
    fn report(&mut self, ui: &mut Ui, rows: &mut Rows) {
        let going = self.sending.lock().unwrap().clone();
        let busy = matches!(going, Some(None));
        let sent = match &going {
            Some(Some(Ok(id))) => Some(id.clone()),
            _ => None,
        };
        let title = match &sent {
            Some(id) => trf!("Sent: {}", id),
            None => tr!("Send diagnostics").into(),
        };
        let note = match (&sent, busy) {
            (Some(_), _) => tr!("Give us this number when you write"),
            (None, true) => tr!("Sending…"),
            _ => tr!("When Figaro works badly. Keys, mail and names are taken out"),
        };
        let tail = match (&sent, busy) {
            (Some(_), _) => Tail::Button(tr!("Copy")),
            (None, true) => Tail::None,
            _ => Tail::Main(tr!("Send")),
        };
        let icon = if sent.is_some() { Icon::Check } else { Icon::Update };
        if rows.row(ui, Row::new(Lead::Icon(icon), &title, note, tail), (true, false)).row && !busy && !self.sample {
            match sent {
                Some(id) => ui.ctx().copy_text(id),
                None => {
                    *self.sending.lock().unwrap() = Some(None);
                    let (c, sending, ctx) = (self.report.clone(), self.sending.clone(), ui.ctx().clone());
                    std::thread::spawn(move || {
                        let said = crate::report::gather(&c).send();
                        *sending.lock().unwrap() = Some(Some(said));
                        ctx.request_repaint();
                    });
                }
            }
        }
        let open = self.report_open;
        let more = Row::new(Lead::Icon(Icon::Search), tr!("What goes"), tr!("Choose, add a few words, look through it first"), Tail::Fold(open));
        if rows.row(ui, more, (false, !open)).row {
            self.report_open = !open;
        }
        let shown = self.showing.lock().unwrap().clone();
        let gathering = matches!(shown, Some(None));
        if open {
            let c = &mut self.report;
            let tick = |ui: &Ui, rows: &mut Rows, on: &mut bool, icon: Icon, title: &str, note: &str| {
                if rows.row(ui, Row::new(Lead::Icon(icon), title, note, Tail::Switch(*on)), (false, false)).row {
                    *on = !*on;
                }
            };
            tick(ui, rows, &mut c.logs, Icon::Clock, tr!("Logs and settings"), tr!("How long each step took, the errors, the settings without keys"));
            tick(ui, rows, &mut c.task, Icon::File, tr!("The last task"), tr!("What Figaro read on the screen and did, when its pages are kept"));
            tick(ui, rows, &mut c.screenshots, Icon::Screen, tr!("Its screenshots"), tr!("They show everything that was on the screen"));
            rows.field(ui, tr!("What went wrong"), tr!("In a few words"), &mut c.note, false, (false, false));
            if rows.row(ui, Row::new(Lead::Icon(Icon::Search), tr!("See what goes"), if gathering { tr!("Gathering the files…") } else { tr!("The files open in a folder; nothing is sent") }, if gathering { Tail::None } else { Tail::Button(tr!("Show")) }), (false, true)).row && !gathering && !self.sample {
                let (c, showing, ctx) = (c.clone(), self.showing.clone(), ui.ctx().clone());
                *showing.lock().unwrap() = Some(None);
                std::thread::spawn(move || {
                    let failed = match crate::report::gather(&c).lay_out(&std::env::temp_dir()) {
                        Ok(dir) => {
                            super::open(&dir.display().to_string());
                            None
                        }
                        Err(e) => Some(e),
                    };
                    *showing.lock().unwrap() = failed.map(Some);
                    ctx.request_repaint();
                });
            }
        }
        if let Some(Some(e)) = &shown {
            rows.note_in(ui, e, rows.look.red);
        }
        if let Some(Some(Err(e))) = &going {
            rows.note_in(ui, e, rows.look.red);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_library_of_the_list_has_its_licence_on_the_page() {
        let all = crate::licences::TEXT;
        let page = read(all);
        let libraries = all.split("\nLIBRARIES\n").nth(1).unwrap().split("\nNOTICES\n").next().unwrap();
        for l in libraries.lines().filter(|l| l.ends_with(')') && !l.contains("(inside")) {
            let mut w = l.split(' ');
            let name = format!("{} {}", w.next().unwrap(), w.next().unwrap());
            let has = page.iter().any(|p| p.name == l || p.users.iter().any(|u| *u == name || u.starts_with(&format!("{name},"))));
            assert!(has, "{l}");
        }
        assert!(page.iter().all(|p| p.text.len() > 100), "{:?}", page.iter().filter(|p| p.text.len() <= 100).map(|p| p.name).collect::<Vec<_>>());
        assert!(page[0].name.starts_with("Hugeicons") && page[1].name.starts_with("Inter"));
    }
}
