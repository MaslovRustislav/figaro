//! “Updates”: is there a newer version, the button that installs it, and what changed in each.
use super::art::Icon;
use super::kit::{Lead, Row, Rows, Tail};
use super::look::{GOOD, TILE_ORANGE};
use crate::update::Offer;
use crate::{tr, trf};
use eframe::egui::{Context, Ui};
use std::sync::{Arc, Mutex};

// copied by build.rs from the root of the repository, or from the crate
const CHANGES_EN: &str = include_str!(concat!(env!("OUT_DIR"), "/CHANGELOG.md"));
const CHANGES_RU: &str = include_str!(concat!(env!("OUT_DIR"), "/CHANGELOG.ru.md"));

/// The two changelogs as one text: each English line with its Russian under it as
/// `  ru: …`, the form `read` takes. The files match line for line.
fn together(en: &str, ru: &str) -> String {
    let mut out = String::with_capacity(en.len() + ru.len());
    for (e, r) in en.lines().zip(ru.lines()) {
        out.push_str(e);
        out.push('\n');
        let said = r.strip_prefix("- ").unwrap_or(r);
        if !e.is_empty() && !e.starts_with('#') && r != e {
            out.push_str("  ru: ");
            out.push_str(said);
            out.push('\n');
        }
    }
    out
}

fn changes() -> &'static str {
    static ALL: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    ALL.get_or_init(|| together(CHANGES_EN, CHANGES_RU))
}

#[derive(Clone, Default)]
enum Standing {
    #[default]
    NotAsked,
    Asking,
    Latest,
    /// Nothing is released yet.
    Nothing,
    Newer(Offer),
    #[cfg(any(target_os = "macos", windows))]
    Installing,
    Failed(String),
}

#[derive(Debug, PartialEq)]
enum Part {
    /// What the version is about.
    Words(String),
    /// “New”, “Fixed”.
    Head(String),
    Change(String),
}

struct Version {
    /// None: not out yet.
    number: Option<String>,
    date: String,
    parts: Vec<Part>,
}

pub struct Page {
    mine: Option<String>,
    can_install: bool,
    standing: Arc<Mutex<Standing>>,
    versions: Vec<Version>,
    /// The language `versions` were read in: another one is chosen, they are read anew.
    read_russian: bool,
    open: Option<usize>,
    sample: bool,
    /// Looking by itself has begun: once, when the window is first drawn.
    watching: bool,
}

/// The change as this computer has it: None for one of the other system.
fn for_here(line: &str) -> Option<&str> {
    let (ours, others) = if cfg!(target_os = "macos") { ("(Mac)", "(Windows)") } else { ("(Windows)", "(Mac)") };
    if line.ends_with(others) {
        return None;
    }
    Some(line.strip_suffix(ours).unwrap_or(line).trim_end())
}

/// The file's form is described in `scripts/changelog.sh`.
fn read(all: &str, russian: bool) -> Vec<Version> {
    let mut out: Vec<Version> = Vec::new();
    // the Russian under a line that is for another system goes with it
    let mut kept = false;
    for l in all.lines() {
        if let Some(h) = l.strip_prefix("## ") {
            let (number, date) = h.split_once(" - ").unwrap_or((h, ""));
            out.push(Version { number: (number != "Unreleased").then(|| number.into()), date: date.into(), parts: Vec::new() });
            kept = false;
            continue;
        }
        let Some(v) = out.last_mut() else { continue };
        if let Some(ru) = l.trim_start().strip_prefix("ru: ").filter(|_| l.starts_with(' ')) {
            if let Some((p, t)) = v.parts.last_mut().zip(for_here(ru)).filter(|_| russian && kept) {
                match p {
                    Part::Words(s) | Part::Head(s) | Part::Change(s) => *s = t.into(),
                }
            }
            continue;
        }
        let part = if let Some(h) = l.strip_prefix("### ") {
            Some(Part::Head(match h {
                "New" => tr!("New").into(),
                "Better" => tr!("Better").into(),
                "Fixed" => tr!("Fixed").into(),
                _ => h.into(),
            }))
        } else if let Some(c) = l.strip_prefix("- ") {
            for_here(c).map(|c| Part::Change(c.into()))
        } else {
            (!l.trim().is_empty()).then(|| Part::Words(l.trim().into()))
        };
        if !l.trim().is_empty() {
            kept = part.is_some();
        }
        v.parts.extend(part);
    }
    // a heading with nothing left under it
    for v in &mut out {
        let parts = std::mem::take(&mut v.parts);
        let mut parts = parts.into_iter().peekable();
        while let Some(p) = parts.next() {
            if !matches!(p, Part::Head(_)) || parts.peek().is_some_and(|n| !matches!(n, Part::Head(_))) {
                v.parts.push(p);
            }
        }
    }
    out
}

impl Page {
    pub fn new() -> Page {
        Page { mine: crate::update::mine(), can_install: crate::update::can_install(), standing: Default::default(), versions: read(changes(), lang::russian()), read_russian: lang::russian(), open: Some(0), sample: false, watching: false }
    }

    pub fn demo(newer: bool) -> Page {
        let mut offer = Offer::default();
        offer.version = "0.5.0".into();
        let standing = if newer { Standing::Newer(offer) } else { Standing::Latest };
        Page { mine: Some("0.4.0".into()), can_install: true, standing: Arc::new(Mutex::new(standing)), versions: read(changes(), lang::russian()), read_russian: lang::russian(), open: Some(0), sample: true, watching: true }
    }

    fn ask(&self, ctx: &Context) {
        if self.sample {
            return;
        }
        *self.standing.lock().unwrap() = Standing::Asking;
        let (standing, ctx) = (self.standing.clone(), ctx.clone());
        std::thread::spawn(move || {
            let said = match crate::update::newer() {
                Ok(Some(o)) => Standing::Newer(o),
                Ok(None) => Standing::Latest,
                Err(e) if e == crate::update::none_yet() => Standing::Nothing,
                Err(e) => Standing::Failed(e),
            };
            *standing.lock().unwrap() = said;
            ctx.request_repaint();
        });
    }

    /// Looks for a newer version now and every few hours, so that the plate shows without opening this page.
    pub fn watch(&mut self, ctx: &Context) {
        if self.watching || !self.can_install {
            return;
        }
        self.watching = true;
        let (standing, ctx) = (self.standing.clone(), ctx.clone());
        std::thread::spawn(move || loop {
            let busy = matches!(*standing.lock().unwrap(), Standing::Asking | Standing::Newer(_));
            #[cfg(any(target_os = "macos", windows))]
            let busy = busy || matches!(*standing.lock().unwrap(), Standing::Installing);
            if !busy {
                if let Ok(Some(o)) = crate::update::newer() {
                    *standing.lock().unwrap() = Standing::Newer(o);
                    ctx.request_repaint();
                }
            }
            std::thread::sleep(std::time::Duration::from_secs(6 * 60 * 60));
        });
    }

    /// Whether the plate is up, so the list leaves it room.
    pub fn shows_plate(&self) -> bool {
        let s = self.standing.lock().unwrap();
        #[cfg(any(target_os = "macos", windows))]
        if matches!(*s, Standing::Installing) {
            return true;
        }
        matches!(*s, Standing::Newer(_)) && self.can_install
    }

    /// The green plate at the foot of `list` while a new version waits; a press installs it.
    pub fn plate(&mut self, ui: &Ui, list: eframe::egui::Rect) {
        let standing = self.standing.lock().unwrap().clone();
        let bottom = eframe::egui::pos2(list.center().x, list.bottom() - 14.0);
        match standing {
            Standing::Newer(o) if self.can_install => {
                let words = trf!("Update to {}", o.version);
                if super::kit::update_plate(ui, bottom, &words, false) && !self.sample {
                    #[cfg(any(target_os = "macos", windows))]
                    self.install(o, ui.ctx());
                }
            }
            #[cfg(any(target_os = "macos", windows))]
            Standing::Installing => {
                super::kit::update_plate(ui, bottom, tr!("Updating"), true);
            }
            _ => {}
        }
    }

    #[cfg(any(target_os = "macos", windows))]
    fn install(&self, offer: Offer, ctx: &Context) {
        *self.standing.lock().unwrap() = Standing::Installing;
        let (standing, ctx) = (self.standing.clone(), ctx.clone());
        std::thread::spawn(move || {
            // when it goes well, this process ends and the new one opens
            if let Err(e) = crate::update::put(&offer) {
                *standing.lock().unwrap() = Standing::Failed(e);
                ctx.request_repaint();
            }
        });
    }

    pub fn show(&mut self, ui: &mut Ui, rows: &mut Rows) {
        if matches!(*self.standing.lock().unwrap(), Standing::NotAsked) {
            self.ask(ui.ctx());
        }
        let standing = self.standing.lock().unwrap().clone();
        let check = tr!("Check");
        let mine = match &self.mine {
            Some(v) => trf!("You have {}", v),
            None => tr!("You have a build of your own").into(),
        };
        rows.gap();
        let (lead, title, note, tail) = match &standing {
            Standing::NotAsked | Standing::Asking => (Lead::Icon(Icon::Update), tr!("Checking…").to_string(), mine, Tail::None),
            Standing::Latest => (Lead::Mark(Icon::Check, GOOD), tr!("This is the latest version").into(), mine, Tail::Button(check)),
            Standing::Nothing => (Lead::Icon(Icon::Update), tr!("No releases yet").into(), mine, Tail::Button(check)),
            Standing::Newer(o) => (Lead::Mark(Icon::Download, TILE_ORANGE), trf!("Version {} is out", o.version), mine, Tail::Button(if self.can_install { tr!("Install") } else { tr!("Open the page") })),
            #[cfg(any(target_os = "macos", windows))]
            Standing::Installing => (Lead::Icon(Icon::Download), tr!("Downloading and checking…").into(), tr!("Figaro will close and open again by itself").into(), Tail::None),
            Standing::Failed(e) => (Lead::Icon(Icon::Update), tr!("Could not check or install").into(), e.clone(), Tail::Button(tr!("Try again"))),
        };
        let ink = matches!(standing, Standing::Failed(_)).then_some(rows.look.red);
        if rows.row(ui, Row::new(lead, &title, &note, tail).ink(ink), (true, true)).row && !self.sample {
            match standing {
                #[cfg(any(target_os = "macos", windows))]
                Standing::Newer(o) if self.can_install => self.install(o, ui.ctx()),
                Standing::Newer(o) => ui.ctx().open_url(eframe::egui::OpenUrl::new_tab(o.page)),
                _ => self.ask(ui.ctx()),
            }
        }
        if self.can_install {
            rows.note(ui, tr!("Figaro also looks by itself a few times a day. A new version is installed only when you press the button."));
        }

        if self.read_russian != lang::russian() {
            self.read_russian = lang::russian();
            self.versions = read(changes(), self.read_russian);
        }
        rows.caption(ui, tr!("What has changed"));
        let n = self.versions.len();
        let listed = self.versions.iter().any(|v| v.number.is_some() && v.number == self.mine);
        let mut press = None;
        for (k, v) in self.versions.iter().enumerate() {
            let open = self.open == Some(k);
            let title = match (&v.number, &self.mine) {
                (Some(v), _) => trf!("Version {}", v),
                // released before its part of the file got a number
                (None, Some(mine)) if !listed => trf!("Version {}", mine),
                _ => tr!("In the next version").into(),
            };
            let shut = k + 1 == n && !open;
            if ui.push_id(k, |ui| rows.row(ui, Row::new(Lead::Icon(Icon::Clock), &title, &v.date, Tail::Fold(open)), (k == 0, shut)).row).inner {
                press = Some((!open).then_some(k));
            }
            if open {
                for (i, p) in v.parts.iter().enumerate() {
                    let last = i + 1 == v.parts.len();
                    match p {
                        Part::Change(t) => rows.item(ui, None, t, "", "", (false, last, last && k + 1 == n)),
                        Part::Words(t) => rows.text(ui, t, last && k + 1 == n),
                        Part::Head(t) => rows.head(ui, t),
                    }
                }
            }
        }
        if let Some(o) = press {
            self.open = o;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_changes_are_read_in_both_languages() {
        let t = "# Changes\n\nnot shown\n\n## Unreleased\n\nAll.\n  ru: Всё.\n\n### New\n\n- **A.** b. (Mac)\n  ru: **А.** б. (Mac)\n- c. (Windows)\n  ru: в. (Windows)\n\n### Fixed\n\n## 0.3.0 - 2026-12-19\n\n### Doing\n  ru: Дела\n\n- d\n";
        let ru = lang::with(true, || read(t, true));
        assert_eq!((ru.len(), ru[0].number.as_deref(), ru[1].number.as_deref(), ru[1].date.as_str()), (2, None, Some("0.3.0"), "2026-12-19"));
        let ours = if cfg!(target_os = "macos") { "**А.** б." } else { "в." };
        assert_eq!(ru[0].parts, [Part::Words("Всё.".into()), Part::Head("Новое".into()), Part::Change(ours.into())]);
        assert_eq!(ru[1].parts, [Part::Head("Дела".into()), Part::Change("d".into())]);
        let en = read(t, false);
        assert_eq!(en[0].parts[0], Part::Words("All.".into()));
        assert_eq!(en[1].parts[0], Part::Head("Doing".into()));
    }

    /// `CHANGELOG.ru.md` is `CHANGELOG.md` line for line: the same headings at the same places.
    #[test]
    fn the_two_changelogs_match() {
        let (en, ru): (Vec<_>, Vec<_>) = (CHANGES_EN.lines().collect(), CHANGES_RU.lines().collect());
        assert_eq!(en.len(), ru.len(), "CHANGELOG.ru.md must have as many lines as CHANGELOG.md");
        for (k, (e, r)) in en.iter().zip(&ru).enumerate().skip(1) {
            let head = |l: &str| l.starts_with("## ") || l.starts_with("### ");
            assert!(!(head(e) || head(r)) || e == r, "line {}: “{}” and “{}”", k + 1, e, r);
            assert_eq!(e.is_empty(), r.is_empty(), "line {}: one file has a line the other does not", k + 1);
            assert_eq!(e.starts_with("- "), r.starts_with("- "), "line {}: one is an item, the other is not", k + 1);
        }
        assert!(together("# C\n\n- a\n", "# И\n\n- б\n").contains("- a\n  ru: б\n"));
    }

    #[test]
    fn every_version_of_the_real_file_says_something() {
        for russian in [false, true] {
            let all = read(changes(), russian);
            assert!(!all.is_empty() && all.iter().all(|v| v.parts.len() > 1));
        }
    }
}
