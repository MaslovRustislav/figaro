//! The window: a list of sections and the page of the one chosen.

mod about;
mod access;
mod answers;
pub mod art;
#[cfg(target_os = "macos")]
mod beside;
mod engine;
#[cfg(any(target_os = "macos", target_os = "windows"))]
mod fetch;
mod guide;
mod kit;
mod library;
pub mod look;
#[cfg(any(target_os = "macos", target_os = "windows"))]
mod models;
mod providers;
#[cfg(target_os = "macos")]
mod rivals;
mod say;
mod session;
pub mod shot;
mod tasks;
mod updates;
#[cfg(target_os = "macos")]
mod voice;
#[cfg(target_os = "windows")]
#[path = "voice_win.rs"]
mod voice;
mod work;

use crate::tr;
use art::Icon;
use eframe::egui::{self, pos2, vec2, Align2, Color32, Rect, Sense, Ui, UiBuilder};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;
use look::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Page {
    Home,
    Tasks,
    Library,
    Providers,
    Voice,
    Answers,
    Work,
    Access,
    Updates,
    About,
}

#[cfg(target_os = "macos")]
impl From<tasks::Lack> for Page {
    fn from(l: tasks::Lack) -> Page {
        match l {
            tasks::Lack::Access => Page::Access,
            tasks::Lack::Speech => Page::Voice,
            tasks::Lack::Thinker => Page::Providers,
        }
    }
}

impl Page {
    /// Figaro gets its tasks from a chat first of all: until one knows of it, the window
    /// opens on how to connect one, and then on what Figaro does.
    fn first() -> Page {
        let known = dirs::home_dir().is_some_and(|h| crate::chat::connected(&h, crate::setup::Setup::load().chat));
        if known { Page::Tasks } else { Page::Home }
    }

    fn title(self) -> &'static str {
        match self {
            Page::Home => tr!("Connections"),
            Page::Tasks => tr!("Workspace"),
            Page::Library => tr!("Learned tasks"),
            Page::Providers => tr!("AI providers"),
            Page::Voice => tr!("Dictation"),
            Page::Answers => tr!("Spoken answers"),
            Page::Work => tr!("How it works"),
            Page::Access => tr!("Access"),
            Page::Updates => tr!("Updates"),
            Page::About => tr!("About"),
        }
    }

    fn tile(self) -> (Icon, Color32) {
        match self {
            Page::Home => (Icon::Chats, TILE_BLUE),
            Page::Tasks => (Icon::Clock, TILE_ORANGE),
            Page::Library => (Icon::Tool, TILE_TEAL),
            Page::Providers => (Icon::Laptop, TILE_TEAL),
            Page::Voice => (Icon::Mic, TILE_TEAL),
            Page::Answers => (Icon::Volume, TILE_ORANGE),
            Page::Work => (Icon::Settings, TILE_GRAY),
            Page::Access => (Icon::Lock, TILE_BLUE),
            Page::Updates => (Icon::Update, TILE_GREEN),
            Page::About => (Icon::Info, TILE_GRAY),
        }
    }
}

/// The list, with a caption over a group where its rows do not say what they are about.
fn groups() -> Vec<(Option<&'static str>, Vec<Page>)> {
    let mut out = vec![(Some(tr!("Your work")), vec![Page::Tasks, Page::Library]), (Some(tr!("Connections")), vec![Page::Home, Page::Providers])];
    if cfg!(any(target_os = "macos", target_os = "windows")) {
        out.push((Some(tr!("Voice")), vec![Page::Voice, Page::Answers]));
    }
    out.push((Some(tr!("Program")), vec![Page::Work, Page::Access, Page::Updates, Page::About]));
    out
}

pub struct Window {
    page: Page,
    query: String,
    providers: providers::Page,
    about: about::Page,
    tasks: tasks::Page,
    library: library::Page,
    work: work::Page,
    updates: updates::Page,
    engine: engine::Engine,
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    voice: voice::Page,
    #[cfg(target_os = "macos")]
    access: access::Page,
    guide: Option<guide::Guide>,
    /// The set-up was gone through: the list stops offering it.
    set_up: bool,
    #[cfg(target_os = "macos")]
    live: crate::home::Shared,
    /// “Settings…” was pressed in the menu bar, or by the clock.
    asked: Arc<std::sync::Mutex<Option<crate::setup::Asked>>>,
    /// How much the open page scrolls beyond what is on it.
    #[cfg(test)]
    spare: f32,
    /// The colours the system's title bar was given: the dark ones or the light ones.
    #[cfg(target_os = "windows")]
    framed: Option<bool>,
    /// For a picture: this, and not the system's.
    dark: Option<bool>,
}

impl Window {
    fn open_guide(&mut self) {
        #[allow(unused_mut)]
        let mut g = guide::Guide::new();
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        {
            g.fetch = self.voice.models.fetch.take();
        }
        self.guide = Some(g);
    }

    fn new() -> Window {
        Window {
            page: Page::first(),
            query: String::new(),
            providers: providers::Page::new(),
            about: about::Page::new(),
            tasks: Default::default(),
            library: Default::default(),
            work: work::Page::new(),
            updates: updates::Page::new(),
            engine: Default::default(),
            #[cfg(any(target_os = "macos", target_os = "windows"))]
            voice: voice::Page::new(),
            #[cfg(target_os = "macos")]
            access: access::Page::new(),
            set_up: crate::setup::Setup::load().done,
            guide: None,
            #[cfg(target_os = "macos")]
            live: Default::default(),
            asked: Default::default(),
            #[cfg(test)]
            spare: 0.0,
            #[cfg(target_os = "windows")]
            framed: None,
            dark: None,
        }
    }

    fn show(&mut self, ui: &mut Ui) {
        let look = Look::new(self.dark.unwrap_or_else(|| ui.ctx().global_style().visuals.dark_mode));
        let all = ui.max_rect();
        ui.painter().rect_filled(all, 0.0, look.page);
        #[cfg(target_os = "windows")]
        if self.framed != Some(look.dark) && self.dark.is_none() && crate::overlay::tray::frame(&look.page.to_array(), &look.text.to_array()) {
            self.framed = Some(look.dark);
        }
        #[cfg(target_os = "macos")]
        if self.dark.is_none() {
            beside::show(ui.ctx(), &look);
        }
        self.engine.drain(ui.ctx());
        self.work.tick(matches!(self.page, Page::Work | Page::Answers) && self.guide.is_none());
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        self.voice.tick(ui.ctx(), self.page == Page::Voice && self.guide.is_none());
        if let Some(g) = &mut self.guide {
            if OWN_BAR {
                drag(ui, Rect::from_min_size(all.min, vec2(all.width() - 60.0, BAR_H)), "guide-top");
            }
            let over = g.show(
                &mut ui.new_child(UiBuilder::new().id_salt("guide").max_rect(all)),
                all,
                &mut self.providers,
                #[cfg(target_os = "macos")]
                &self.live,
                &look,
            );
            if over {
                #[cfg(any(target_os = "macos", target_os = "windows"))]
                self.voice.reload();
                #[cfg(any(target_os = "macos", target_os = "windows"))]
                {
                    self.voice.models.fetch = g.fetch.take();
                }
                self.guide = None;
                self.set_up = crate::setup::Setup::load().done;
            }
            return;
        }
        match self.asked.lock().unwrap().take() {
            Some(crate::setup::Asked::Settings) => self.page = Page::Work,
            Some(crate::setup::Asked::Report) => {
                self.page = Page::About;
                self.about.open_report();
            }
            None => {}
        }
        let list = Rect::from_min_size(all.min, vec2(list_w(all.width()), all.height())).shrink(4.0);
        ui.painter().rect(list, 10.0, look.card, egui::Stroke::new(1.0, look.border), egui::StrokeKind::Inside);
        self.list(&mut ui.new_child(UiBuilder::new().id_salt("list").max_rect(list)), list, &look);
        self.updates.watch(ui.ctx());
        if self.updates.shows_plate() {
            // the foot of the list is the plate's own, not the rows' under it
            let foot = Rect::from_min_max(pos2(list.left() + 1.0, list.bottom() - FOOT), list.max - vec2(1.0, 1.0));
            let round = egui::CornerRadius { nw: 0, ne: 0, sw: 9, se: 9 };
            ui.painter().rect_filled(foot, round, look.card);
            ui.painter().hline(list.x_range(), foot.top() - 0.5, egui::Stroke::new(1.0, look.border));
        }
        self.updates.plate(&ui.new_child(UiBuilder::new().id_salt("update-plate").max_rect(list)), list);
        let body = Rect::from_min_max(pos2(list.right() + 4.0, all.top()), all.max);
        self.body(&mut ui.new_child(UiBuilder::new().id_salt("page").max_rect(body)), body, &look);
    }

    /// Figaro and the sections.
    fn list(&mut self, ui: &mut Ui, area: Rect, look: &Look) {
        ui.set_clip_rect(area);
        // the window's own buttons stand at the left of this strip
        let bar = Rect::from_min_size(area.min, vec2(area.width(), if OWN_BAR { 38.0 } else { 6.0 }));
        if OWN_BAR {
            drag(ui, bar, "list-top");
            kit::line(ui.painter(), bar.center(), Align2::CENTER_CENTER, "Figaro", med(BODY), look.text, 120.0);
        }
        let field = Rect::from_min_size(pos2(area.left() + 10.0, bar.bottom() + 4.0), vec2(area.width() - 20.0, 30.0));
        kit::search(ui, field, tr!("Search"), &mut self.query, look);
        ui.painter().hline(area.x_range(), field.bottom() + 10.5, egui::Stroke::new(1.0, look.border));

        // room at the foot for the plate of a new version
        let foot = if self.updates.shows_plate() { FOOT } else { 1.0 };
        let rest = Rect::from_min_max(pos2(area.left(), field.bottom() + 11.0), area.max - vec2(0.0, foot));
        let mut ui = ui.new_child(UiBuilder::new().id_salt("sections").max_rect(rest));
        ui.set_clip_rect(rest);
        egui::ScrollArea::vertical().auto_shrink(false).show(&mut ui, |ui| {
            ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
            let w = ui.available_width();
            let (r, _) = ui.allocate_exact_size(vec2(w, 84.0), Sense::hover());
            art::face(ui.painter(), pos2(r.left() + 44.0, r.center().y), 60.0);
            kit::line(ui.painter(), pos2(r.left() + 84.0, r.center().y - 10.0), Align2::LEFT_CENTER, "Figaro", med(BODY), look.text, w - 96.0);
            kit::line(ui.painter(), pos2(r.left() + 84.0, r.center().y + 10.0), Align2::LEFT_CENTER, &self.providers.who(), reg(NOTE), look.gray, w - 96.0);

            if !self.set_up {
                let (r, _) = ui.allocate_exact_size(vec2(w, ROW), Sense::hover());
                let band = r.shrink2(vec2(6.0, 0.0));
                let word = tr!("Finish setting up");
                let b = kit::press(ui, band, ui.scope_id().with("guide"), word);
                kit::shade(ui.painter(), band, ROW / 2.0, &b, look);
                art::icon(ui.painter(), Icon::Filters, pos2(r.left() + 30.0, r.center().y), 20.0, look.accent);
                kit::line(ui.painter(), pos2(r.left() + 54.0, r.center().y), Align2::LEFT_CENTER, word, reg(BODY), look.accent, w - 90.0);
                if b.clicked() {
                    self.open_guide();
                }
            }

            let asked = self.query.trim().to_lowercase();
            let mut any = false;
            for (caption, pages) in groups() {
                let found: Vec<Page> = pages.into_iter().filter(|p| p.title().to_lowercase().contains(&asked)).collect();
                if found.is_empty() {
                    continue;
                }
                any = true;
                ui.add_space(8.0);
                if let Some(c) = caption {
                    let (r, _) = ui.allocate_exact_size(vec2(w, 24.0), Sense::hover());
                    kit::line(ui.painter(), pos2(r.left() + 18.0, r.center().y), Align2::LEFT_CENTER, c, reg(SMALL), look.gray, w - 36.0);
                }
                for p in found {
                    self.section(ui, p, w, look);
                }
            }
            if !any {
                let (r, _) = ui.allocate_exact_size(vec2(w, ROW), Sense::hover());
                kit::line(ui.painter(), r.center(), Align2::CENTER_CENTER, tr!("Nothing found"), reg(BODY), look.gray, w - 36.0);
            }
        });
    }

    fn section(&mut self, ui: &mut Ui, page: Page, w: f32, look: &Look) {
        let (r, _) = ui.allocate_exact_size(vec2(w, ROW), Sense::hover());
        let band = r.shrink2(vec2(6.0, 0.0));
        let resp = kit::press(ui, band, ui.scope_id().with(page.title()), page.title());
        let chosen = self.page == page;
        let p = ui.painter();
        if chosen {
            p.rect_filled(band, ROW / 2.0, look.select);
        }
        kit::shade(p, band, ROW / 2.0, &resp, look);
        let (icon, colour) = page.tile();
        let c = pos2(r.left() + 30.0, r.center().y);
        p.rect_filled(Rect::from_center_size(c, vec2(TILE, TILE)), TILE_RADIUS, if chosen { Color32::WHITE } else { colour });
        art::icon(p, icon, c, 18.0, if chosen { look.select } else { Color32::WHITE });
        kit::line(p, pos2(r.left() + 54.0, r.center().y), Align2::LEFT_CENTER, page.title(), reg(BODY), if chosen { Color32::WHITE } else { look.text }, w - 90.0);
        art::icon(p, Icon::Chevron, pos2(r.right() - 20.0, r.center().y), 22.0, if chosen { Color32::WHITE } else { look.gray });
        if resp.clicked() {
            self.page = page;
        }
    }

    fn body(&mut self, ui: &mut Ui, area: Rect, look: &Look) {
        ui.set_clip_rect(area);
        let head = Rect::from_min_size(area.min, vec2(area.width(), BAR_H));
        let under = Rect::from_min_max(pos2(area.left(), head.bottom()), area.max);
        let mut page = ui.new_child(UiBuilder::new().id_salt(("body", self.page.title())).max_rect(under));
        page.set_clip_rect(under);
        let _scrolled = egui::ScrollArea::vertical().id_salt(self.page.title()).auto_shrink(false).show(&mut page, |ui| {
            let w = (under.width() - 2.0 * PAGE_SIDE).min(COLUMN);
            let top = ui.next_widget_position().y;
            let mut rows = kit::Rows { x: under.center().x - w / 2.0, y: top, w, look: *look };
            match self.page {
                Page::Providers => self.providers.show(ui, &mut rows),
                Page::Library => self.library.show(ui, &mut rows, self.engine.sample),
                Page::Home => {
                    #[cfg(target_os = "macos")]
                    let voice = {
                        let l = self.live.lock().unwrap();
                        (l.checked && !l.busy).then_some(l.ear && l.pilot)
                    };
                    #[cfg(not(target_os = "macos"))]
                    let voice = None;
                    match self.providers.show_home(ui, &mut rows, voice) {
                        #[cfg(target_os = "macos")]
                        providers::Home::Voice => {
                            if let Some(l) = tasks::enable(&self.live, ui) {
                                self.page = l.into();
                            }
                        }
                        _ => {}
                    }
                }
                Page::About => self.about.show(ui, &mut rows),
                Page::Work => {
                    self.work.show(ui, &mut rows, &mut self.engine);
                    if std::mem::take(&mut self.work.again) {
                        self.open_guide();
                    }
                }
                Page::Answers => self.work.answers(ui, &mut rows),
                Page::Updates => self.updates.show(ui, &mut rows),
                #[cfg(target_os = "macos")]
                Page::Tasks => {
                    if let Some(l) = self.tasks.show(ui, &mut rows, &self.engine, (&self.live, &mut self.work)) {
                        self.page = l.into();
                    }
                }
                #[cfg(target_os = "macos")]
                Page::Voice => self.voice.show(ui, &mut rows, &self.providers.who()),
                #[cfg(target_os = "windows")]
                Page::Voice => self.voice.show(ui, &mut rows),
                #[cfg(target_os = "macos")]
                Page::Access => {
                    let live = self.live.lock().unwrap().clone();
                    self.access.show(ui, &mut rows, &live, &self.engine, &self.work.brain);
                }
                #[cfg(not(target_os = "macos"))]
                Page::Access => access::leaves(ui, &mut rows, &self.work.brain),
                // the list has no Dictation there
                #[cfg(not(target_os = "macos"))]
                _ => drop(self.tasks.show(ui, &mut rows, &self.engine)),
            }
            // the fields inside have moved the cursor, so the place is named, not added to it
            ui.allocate_rect(Rect::from_min_size(pos2(under.left(), top), vec2(under.width(), rows.y - top + 40.0)), Sense::hover());
            rows.y - top + 40.0
        });
        #[cfg(test)]
        {
            self.spare = _scrolled.content_size.y - _scrolled.inner;
        }
        if OWN_BAR {
            drag(ui, head, "page-top");
            kit::line(ui.painter(), head.center(), Align2::CENTER_CENTER, self.page.title(), med(BODY), look.text, area.width() - 80.0);
        } else {
            // a heading over the column, as Windows' own settings have it
            let w = (area.width() - 2.0 * PAGE_SIDE).min(COLUMN);
            kit::line(ui.painter(), pos2(head.center().x - w / 2.0, head.center().y), Align2::LEFT_CENTER, self.page.title(), med(20.0), look.text, w);
        }
    }
}

/// The height of the list's foot with the plate of a new version.
const FOOT: f32 = 64.0;

/// macOS: the page goes up to the window's edge, so the strip at the top is ours. Windows has
/// its own title bar over it, with the name and the buttons.
const OWN_BAR: bool = cfg!(target_os = "macos");

/// An empty strip at the top moves the window; pressed twice, it zooms it.
fn drag(ui: &Ui, r: Rect, salt: &str) {
    let resp = ui.interact(r, ui.scope_id().with(salt), Sense::click_and_drag());
    if resp.drag_started() {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
    if resp.double_clicked() {
        let zoomed = ui.input(|i| i.viewport().maximized).unwrap_or(false);
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Maximized(!zoomed));
    }
}

impl eframe::App for Window {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.show(ui);
    }

    /// What was typed into a field the person did not leave.
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.work.tick(false);
        #[cfg(target_os = "macos")]
        self.voice.keep_now();
    }
}

/// Shows a file in Finder or Explorer.
fn reveal(path: &str) {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        // Explorer wants the quotes round the path alone
        let _ = Command::new("explorer").raw_arg(format!("/select,\"{path}\"")).spawn();
    }
    #[cfg(not(target_os = "windows"))]
    let _ = Command::new("/usr/bin/open").arg("-R").arg(path).spawn();
}

/// Opens a file with the program it belongs to.
fn open(path: &str) {
    let _ = Command::new(if cfg!(target_os = "windows") { "explorer" } else { "/usr/bin/open" }).arg(path).spawn();
}

/// The program for notes every computer with this system has, for the examples.
fn notes() -> &'static str {
    if cfg!(target_os = "windows") { tr!("Notepad") } else { tr!("Notes") }
}

/// Figaro's face for the Dock and the taskbar.
fn face() -> egui::IconData {
    const SIDE: u32 = 256;
    egui::IconData { rgba: crate::logo::icon_image(SIDE).into_raw(), width: SIDE, height: SIDE }
}

pub fn run() -> i32 {
    // the shortcut pressed again: Windows starts the program once more, macOS raises it itself
    #[cfg(target_os = "windows")]
    if crate::overlay::tray::raise_window() {
        return 0;
    }
    #[cfg(target_os = "macos")]
    crate::overlay::mac::enter_dock();
    let viewport = egui::ViewportBuilder::default().with_title("Figaro").with_inner_size([1040.0, 700.0]).with_min_inner_size([800.0, 520.0]).with_fullsize_content_view(true).with_title_shown(false).with_titlebar_shown(false);
    // without one, eframe puts its own in the Dock; the bundle has ours in it
    let face = if cfg!(target_os = "macos") && crate::identity::bundle_path().is_some() { Default::default() } else { face() };
    let viewport = viewport.with_icon(face);
    let options = eframe::NativeOptions { viewport, renderer: eframe::Renderer::Glow, ..Default::default() };
    #[cfg(target_os = "windows")]
    let without_opengl = eframe::NativeOptions { viewport: options.viewport.clone(), renderer: eframe::Renderer::Wgpu, ..Default::default() };
    let made = eframe::run_native("Figaro", options, make());
    // A virtual machine or a remote session may have no OpenGL 2. DirectX 12 is in every
    // Windows, and draws on the processor when there is no graphics card.
    #[cfg(target_os = "windows")]
    let made = made.or_else(|e| match e {
        eframe::Error::OpenGL(_) | eframe::Error::Glutin(_) | eframe::Error::NoGlutinConfigs(..) => {
            eprintln!("No OpenGL for the window ({}): trying DirectX.", e);
            eframe::run_native("Figaro", without_opengl, make())
        }
        e => Err(e),
    });
    match made {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("The window cannot open: {}", e);
            // started from the shortcut, nobody sees the line above
            #[cfg(target_os = "windows")]
            say_it_cannot_open(&e.to_string());
            1
        }
    }
}

#[cfg(target_os = "windows")]
fn say_it_cannot_open(why: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR};
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let (text, title) = (wide(&crate::trf!("Figaro cannot open its window on this computer: {}", why)), wide("Figaro"));
    unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_ICONERROR) };
}

/// What makes the window once there is something to draw it with.
fn make() -> eframe::AppCreator<'static> {
    Box::new(|cc| {
        art::fonts(&cc.egui_ctx);
        crate::chat::bring();
        let mut w = Window::new();
        w.engine.watch(&cc.egui_ctx);
        #[cfg(target_os = "macos")]
        {
            let ctx = cc.egui_ctx.clone();
            crate::home::watch(w.live.clone(), move || ctx.request_repaint());
        }
        #[cfg(target_os = "windows")]
        crate::ear::start_when_set_up();
        // the menu bar is another process: it leaves word, and the window looks for it
        let (asked, ctx) = (w.asked.clone(), cc.egui_ctx.clone());
        std::thread::spawn(move || loop {
            if let Some(a) = crate::setup::asked() {
                *asked.lock().unwrap() = Some(a);
                ctx.request_repaint();
            }
            std::thread::sleep(Duration::from_millis(250));
        });
        if !crate::setup::Setup::load().done {
            w.guide = Some(guide::Guide::new());
        }
        Ok(Box::new(w))
    })
}

const VIEWS: &str = "tasks|tasks-none|tasks-access|tasks-working|tasks-asking|library|providers|providers-ollama|providers-none|providers-no-model|home|voice|voice-load|voice-delete|voice-service|answers|answers-server|answers-other|work|work-more|work-octopus|access|access-missing|updates|updates-new|about|beside|guide-hello|guide-hello-face|guide-brain|guide-brain-unchosen|guide-brain-sign-in|guide-brain-no-model|guide-access|guide-access-text|guide-access-done|guide-key|guide-key-held|guide-key-done|guide-key-refused|guide-key-text|guide-stop|guide-stop-done|guide-ready|guide-ready-text|guide-ready-done|guide-ready-load|guide-ready-almost|guide-hello-windows|guide-hello-windows-voice|guide-key-windows|guide-key-windows-voice|guide-key-windows-model|guide-key-held-windows-voice|guide-key-done-windows-voice|guide-stop-windows|guide-ready-windows|guide-ready-windows-voice|guide-ready-windows-model|voice-key";

/// `--window-snapshot OUT.png [VIEW] [dark] [wide|small] [HEIGHT]`: the window with made-up settings, drawn in memory.
pub fn snapshot(args: &[String]) -> i32 {
    let Some(out) = args.first() else {
        eprintln!("--window-snapshot OUT.png [{VIEWS}] [dark] [wide|small] [HEIGHT]");
        return 2;
    };
    let view = args.get(1).map_or("", |s| s.as_str());
    let height = args.iter().skip(1).find_map(|a| a.parse::<f32>().ok()).unwrap_or(700.0).clamp(300.0, 4000.0);
    let width = if args.iter().any(|a| a == "wide") { 1728.0 } else if args.iter().any(|a| a == "small") { 800.0 } else { 1040.0 };
    let mut w = Window::new();
    w.dark = Some(args.iter().any(|a| a == "dark"));
    w.providers = providers::Page::demo(view);
    w.about = about::Page::demo();
    w.work = work::Page::demo(view);
    w.updates = updates::Page::demo(view == "updates-new");
    w.engine = engine::Engine::demo(view != "tasks-none");
    if matches!(view, "tasks-working" | "tasks-asking") {
        w.engine.act.apply(&serde_json::json!({"type": "task", "on": true}));
        w.engine.act.set_phase(crate::activity::Phase::Working);
        if view == "tasks-asking" {
            w.engine.act.apply(&serde_json::json!({"type": "asking", "on": true}));
        }
    }
    w.page = match view.split('-').next().unwrap_or("") {
        "home" => Page::Home,
        "library" => Page::Library,
        "voice" => Page::Voice,
        "answers" => Page::Answers,
        "work" => Page::Work,
        "access" => Page::Access,
        "updates" => Page::Updates,
        "about" => Page::About,
        "providers" => Page::Providers,
        _ => Page::Tasks,
    };
    #[cfg(target_os = "windows")]
    {
        w.voice = voice::Page::demo(view);
    }
    w.guide = view.strip_prefix("guide-").and_then(guide::Guide::demo);
    #[cfg(target_os = "macos")]
    {
        (w.voice, w.access) = (voice::Page::demo(view), access::Page::demo());
        let missing = matches!(view, "guide-access" | "access-missing" | "tasks-access");
        *w.live.lock().unwrap() = crate::home::demo(missing);
        if missing {
            w.live.lock().unwrap().needs.accessibility = false;
        }
        if view == "beside" {
            let look = Look::new(w.dark == Some(true));
            let pic = shot::draw(vec2(380.0, 196.0), 2.0, art::fonts, |ui| beside::panel(ui, crate::allow::List::Accessibility, &look));
            return i32::from(pic.image().save(out).is_err());
        }
    }
    match shot::draw(vec2(width, height), 2.0, art::fonts, |ui| w.show(ui)).image().save(out) {
        Ok(()) => {
            println!("{}", out);
            0
        }
        Err(e) => {
            eprintln!("Cannot write {}: {}", out, e);
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_scrolls_no_further_than_its_end() {
        for (_, pages) in groups() {
            for page in pages {
                let mut w = Window::new();
                w.dark = Some(true);
                (w.providers, w.about, w.updates) = (providers::Page::demo(""), about::Page::demo(), updates::Page::demo(false));
                w.work = work::Page::demo("answers-other");
                #[cfg(target_os = "macos")]
                {
                    (w.voice, w.access) = (voice::Page::demo(""), access::Page::demo());
                }
                w.page = page;
                shot::draw(vec2(1040.0, 700.0), 1.0, art::fonts, |ui| w.show(ui));
                assert!(w.spare.abs() < 2.0, "{page:?}: {} px of nothing", w.spare);
            }
        }
    }
}
