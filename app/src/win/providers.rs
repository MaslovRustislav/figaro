//! Who thinks for Figaro and with which model; and the first page: whose chats may call it.
use super::art::{Icon, Logo};
use super::kit::{choices, ChatCard, Lead, Row, Rows, Tail};
use super::look::WARN;
use crate::brain::{Brain, ClaudeModel, OllamaModel, Pulling, Thinker, OLLAMA_MODELS};
use crate::chat::{self, Chat};
use crate::cli::Account;
use crate::{tr, trf};
use eframe::egui::{self, Ui};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How long a copy button says it has copied.
const COPIED_SHOWN: Duration = Duration::from_secs(2);
const LISTEN_POLL: Duration = Duration::from_millis(300);
/// The ear starts recording a moment after it is asked: until then it is not asked whether it records.
const LISTEN_GRACE: Duration = Duration::from_secs(1);

pub const THINKERS: [(Thinker, Logo, &str); 3] = [
    (Thinker::Claude, Logo::Claude, "https://code.claude.com/docs"),
    (Thinker::Codex, Logo::Codex, "https://learn.chatgpt.com/docs/codex/cli"),
    (Thinker::Ollama, Logo::Ollama, "https://ollama.com/download"),
];

/// What a look at this computer found; None: still looking.
#[derive(Clone, Default)]
struct Seen {
    claude: Option<Account>,
    codex: Option<Account>,
    ollama: Option<Result<Vec<OllamaModel>, String>>,
    /// Ollama is on this computer, running or not.
    ollama_here: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Standing {
    Looking,
    Missing,
    /// There, but has to be signed in to, or started.
    NotReady,
    /// Ollama answers, but has no model that sees the screen.
    NoModel,
    Works,
}

/// A sign-in going on in the browser.
struct SignIn {
    who: Thinker,
    cancel: Arc<AtomicBool>,
    /// Whether it went well, once it is over.
    over: Arc<Mutex<Option<bool>>>,
}

/// A model on its way into Ollama.
struct Pull {
    going: Arc<Pulling>,
    over: Arc<Mutex<Option<Result<(), String>>>>,
}

pub struct Page {
    brain: Brain,
    pull: Option<Pull>,
    /// Which row was copied last, and when.
    copied: Option<(usize, Instant)>,
    /// «Listen» was pressed: when, and when the ear was last asked whether it still records.
    listening: Option<(Instant, Instant)>,
    sign_in: Option<SignIn>,
    seen: Arc<Mutex<Seen>>,
    looked: Option<Instant>,
    /// Whether each chat may call Figaro, as its folder says.
    chats: [chat::State; 2],
    error: Option<String>,
    /// Made up for a picture: nothing is looked at and nothing is saved.
    sample: bool,
}

impl Page {
    pub fn new() -> Page {
        Page { brain: Brain::load(), pull: None, copied: None, listening: None, sign_in: None, seen: Default::default(), looked: None, chats: [chat::State::NoProgram; 2], error: None, sample: false }
    }

    pub fn demo(what: &str) -> Page {
        let account = |method: &str| Account { tool: Some("there".into()), checked: true, logged_in: true, method: method.into(), subscription: true, instead: None };
        let mut seen = Seen { claude: Some(account("Claude subscription")), codex: Some(Account { logged_in: false, ..account("") }), ollama: Some(Err(String::new())), ollama_here: false };
        let mut brain = Brain::default();
        match what {
            "providers-ollama" => {
                brain.planner = Thinker::Ollama;
                seen.ollama = Some(Ok(vec![OllamaModel { name: "qwen3.5:4b".into(), gb: 3.3, vision: true }, OllamaModel { name: "gemma4:12b".into(), gb: 8.0, vision: true }]));
            }
            "guide-brain-sign-in" => brain.planner = Thinker::Codex,
            "providers-no-model" | "guide-brain-no-model" => {
                brain.planner = Thinker::Ollama;
                seen.codex = Some(Account { instead: Some("gpt-6.3-astra".into()), ..account("ChatGPT subscription") });
                seen.ollama = Some(Ok(Vec::new()));
            }
            "providers-none" => seen = Seen { claude: Some(Account::default()), codex: Some(Account::default()), ollama: Some(Err(String::new())), ollama_here: false },
            _ => {}
        }
        Page { brain, pull: None, copied: None, listening: None, sign_in: None, seen: Arc::new(Mutex::new(seen)), looked: None, chats: [chat::State::On, chat::State::Off], error: None, sample: true }
    }

    /// Under Figaro's name in the list.
    pub fn who(&self) -> String {
        self.brain.title()
    }

    pub fn planner(&self) -> Thinker {
        self.brain.planner
    }

    pub fn choose(&mut self, who: Thinker) {
        self.set(|b| b.planner = who);
    }

    pub fn standing(&self, who: Thinker) -> (Standing, String) {
        if self.signing(who) {
            return (Standing::NotReady, tr!("Waiting for you in the browser…").into());
        }
        if let Some(part) = self.pulling(who) {
            return (Standing::NoModel, trf!("Downloading the model: {}%", (part * 100.0) as u32));
        }
        standing(who, &self.seen.lock().unwrap())
    }

    /// How far its model has come, while it downloads.
    pub fn pulling(&self, who: Thinker) -> Option<f32> {
        self.pull.as_ref().filter(|_| who == Thinker::Ollama).map(|p| p.going.part())
    }

    /// What went wrong last, in words for the person.
    pub fn wrong(&self) -> Option<String> {
        self.error.as_ref().map(|e| trf!("It did not work: {}", e))
    }

    /// Looks again every few seconds while the page is in front: a program may be installed or signed in to meanwhile.
    pub fn look(&mut self, ctx: &egui::Context) {
        let over = self.sign_in.as_ref().and_then(|s| *s.over.lock().unwrap());
        if let Some(well) = over {
            let cancelled = self.sign_in.take().is_some_and(|s| s.cancel.load(Ordering::Relaxed));
            self.looked = None;
            self.error = (!well && !cancelled).then(|| tr!("the sign-in was not finished").into());
        }
        let pulled = self.pull.as_ref().and_then(|p| Some((p.over.lock().unwrap().take()?, p.going.cancel.load(Ordering::Relaxed))));
        if let Some((r, cancelled)) = pulled {
            self.pull = None;
            self.looked = None;
            self.error = r.err().filter(|_| !cancelled);
        }
        if self.pull.is_some() {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
        if self.sample || (self.looked.is_some() && !ctx.input(|i| i.focused)) || self.looked.is_some_and(|t| t.elapsed() < Duration::from_secs(10)) {
            return;
        }
        self.looked = Some(Instant::now());
        // the menu bar panel chooses too
        self.brain = Brain::load();
        ctx.request_repaint_after(Duration::from_secs(10));
        let home = dirs::home_dir().unwrap_or_default();
        self.chats = [Chat::Claude, Chat::Codex].map(|c| c.state(&home, &chat::command()));
        let (seen, ctx, url) = (self.seen.clone(), ctx.clone(), self.brain.ollama());
        std::thread::spawn(move || {
            let (codex, claude) = crate::cli::accounts_now();
            let ollama = crate::brain::ollama_models(&url);
            *seen.lock().unwrap() = Seen { claude: Some(claude), codex: Some(codex), ollama: Some(ollama), ollama_here: crate::cli::find_tool("ollama").is_some() };
            ctx.request_repaint();
        });
    }

    /// Changes one thing in the file as it is now: the menu bar's panel writes there too.
    fn set(&mut self, change: impl Fn(&mut Brain)) {
        change(&mut self.brain);
        if self.sample {
            return;
        }
        let mut now = Brain::load();
        change(&mut now);
        self.error = now.save().err();
        self.brain = now;
    }

    pub fn show(&mut self, ui: &mut Ui, rows: &mut Rows) {
        self.look(ui.ctx());
        let seen = self.seen.lock().unwrap().clone();
        let planner = self.brain.planner;

        rows.caption(ui, tr!("Who thinks for Figaro"));
        for (k, (who, logo, _)) in THINKERS.into_iter().enumerate() {
            let (standing, about) = self.standing(who);
            let used = who == planner;
            let tail = match standing {
                Standing::NoModel if self.pulling(who).is_some() => Tail::Going(self.mend_word(who, standing), self.pulling(who).unwrap_or(0.0)),
                Standing::Missing | Standing::NotReady | Standing::NoModel => Tail::Button(self.mend_word(who, standing)),
                _ if used => Tail::Used(tr!("In use")),
                _ => Tail::Button(tr!("Choose")),
            };
            let ink = (used && matches!(standing, Standing::Missing | Standing::NotReady | Standing::NoModel)).then_some(WARN);
            if rows.row(ui, Row::new(Lead::Logo(logo), who.title(), &about, tail).ink(ink), (k == 0, k == 2)).row {
                match tail {
                    Tail::Button(_) | Tail::Going(..) if matches!(standing, Standing::Missing | Standing::NotReady | Standing::NoModel) => self.mend(who, standing, ui.ctx()),
                    Tail::Button(_) => self.choose(who),
                    _ => {}
                }
            }
        }
        rows.note(
            ui,
            match planner {
                Thinker::Ollama => tr!("It looks at the screen and decides what to press. Free and without the internet."),
                _ => tr!("It looks at the screen and decides what to press. Works on a plan you already have."),
            },
        );
        if standing(planner, &seen).0 != Standing::Missing {
            rows.gap();
            self.model(ui, rows, &seen);
        }

        self.trouble(ui, rows);
    }

    /// The first page: the two ways to give Figaro a task, a chat with an agent first and the
    /// voice after it, then what can be asked. `voice`: whether it listens, when known.
    pub fn show_home(&mut self, ui: &mut Ui, rows: &mut Rows, voice: Option<bool>) -> Home {
        self.look(ui.ctx());
        rows.hero(
            ui,
            tr!("Say what to do, Figaro does it"),
            tr!("It opens apps, presses and types on this computer by itself, the way you would. Give it tasks from a chat with an agent or by voice."),
        );

        // a chat is how many will use it: first, a card of its own with the page's one filled
        // button, never folded
        let message = if self.sample { chat::message("figaro", "/Applications/Figaro.app/Contents/MacOS/figaro") } else { chat::message(&chat::command(), &chat::full_path()) };
        let card = ChatCard {
            title: tr!("Work with Figaro from a chat"),
            text: tr!("An agent in a chat gives Figaro your tasks and tells you how it went. It needs a short note once."),
            logos: &[Logo::Claude, Logo::Codex],
            who: tr!("Claude Code, Codex, Cursor and other agents on this computer"),
            steps: [tr!("Copy it with the button below"), tr!("Paste it into a new chat and send"), tr!("Write tasks there, naming Figaro")],
            label: tr!("The note, as the chat will see it"),
            message: &message,
            button: if self.just(0) { tr!("Copied: paste it into the chat") } else { tr!("Copy the note") },
            done: self.just(0),
        };
        if rows.chat_card(ui, &card) && !self.sample {
            self.copy(ui, 0, message.clone());
            // from now on the window opens on what Figaro does
            let _ = crate::setup::Setup { chat: true, ..crate::setup::Setup::load() }.save();
        }
        rows.caption(ui, tr!("So as not to paste it each time"));
        for (k, (chat, logo)) in [(Chat::Claude, Logo::Claude), (Chat::Codex, Logo::Codex)].into_iter().enumerate() {
            let state = self.chats[k];
            let on = matches!(state, chat::State::On | chat::State::Old);
            let (about, can) = match state {
                chat::State::NoProgram => (tr!("Not found on this computer"), false),
                chat::State::Foreign => (tr!("Another skill named figaro is there"), false),
                _ if on => (tr!("On: new chats know Figaro without the note"), true),
                _ => (tr!("Switch on, and new chats know Figaro without the note"), true),
            };
            let row = Row::new(Lead::Logo(logo), chat.name(), about, if can { Tail::Switch(on) } else { Tail::None });
            if rows.row(ui, row, (k == 0, k == 1)).row {
                self.connect(k, chat, !on);
            }
        }
        rows.note(ui, tr!("A chat on a website, like ChatGPT or Claude in a browser, cannot control this computer."));

        let mut wanted = Home::Stay;
        if let Some(key) = hold_key(self.sample) {
            rows.caption(ui, tr!("By voice or typed"));
            let typing = if cfg!(target_os = "macos") { tr!("To type instead, press ⌥⇧Space") } else { tr!("To type instead, press Ctrl+Alt+Space") };
            if voice == Some(false) {
                let note = if cfg!(target_os = "macos") { tr!("Now only typed commands: press ⌥⇧Space") } else { tr!("Now only typed commands: press Ctrl+Alt+Space") };
                let row = Row::new(Lead::Icon(Icon::Mic), tr!("The voice is off"), note, Tail::Button(tr!("Turn on")));
                if rows.row(ui, row, (true, true)).row {
                    wanted = Home::Voice;
                }
            } else {
                self.follow(ui);
                let hold = trf!("Hold {} and speak", key);
                let first = trf!("Or press Listen and say “Open {}”", super::notes());
                let word = if self.listening.is_some() { tr!("Done") } else { tr!("Listen to me") };
                if rows.row(ui, Row::new(Lead::Icon(Icon::Mic), &hold, &first, Tail::Button(word)), (true, false)).row && !self.sample {
                    let on = self.listening.is_none();
                    match crate::ear::record(on) {
                        Ok(()) => self.listening = on.then(|| (Instant::now(), Instant::now())),
                        Err(e) => (self.error, self.listening) = (Some(e), None),
                    }
                }
                rows.row(ui, Row::new(Lead::Icon(Icon::Pencil), typing, "", Tail::None), (false, true));
            }
        }

        rows.caption(ui, tr!("What you can ask"));
        let first = trf!("Open {} and write a shopping list", super::notes());
        let asks = [
            (Icon::Pencil, first.as_str()),
            (Icon::Eye, tr!("What is open on the screen?")),
            (Icon::Pencil, tr!("Make six slides about Mars")),
        ];
        for (k, (icon, ask)) in asks.into_iter().enumerate() {
            rows.row(ui, Row::new(Lead::Icon(icon), ask, "", Tail::None), (k == 0, k == 2));
        }
        rows.note(ui, tr!("You stay in charge: Esc stops Figaro at any moment, and before sending, paying or deleting a second model checks that you asked for it."));
        self.trouble(ui, rows);
        wanted
    }

    /// Lets «Done» go back to «Listen» once the recording has ended by itself or by the key.
    fn follow(&mut self, ui: &Ui) {
        let Some((since, asked)) = self.listening else { return };
        ui.ctx().request_repaint_after(LISTEN_POLL);
        if since.elapsed() < LISTEN_GRACE || asked.elapsed() < LISTEN_POLL {
            return;
        }
        let records = crate::ear::status().is_some_and(|s| s["phase"] == "listening" || s["phase"] == "recording");
        self.listening = records.then(|| (since, Instant::now()));
    }

    fn just(&self, k: usize) -> bool {
        self.copied.is_some_and(|(at, when)| at == k && when.elapsed() < COPIED_SHOWN)
    }

    fn copy(&mut self, ui: &Ui, k: usize, text: String) {
        ui.ctx().copy_text(text);
        self.copied = Some((k, Instant::now()));
        ui.ctx().request_repaint_after(COPIED_SHOWN);
    }

    fn trouble(&self, ui: &Ui, rows: &mut Rows) {
        if let Some(e) = self.wrong() {
            rows.note_in(ui, &e, rows.look.red);
        }
    }

    pub fn signing(&self, who: Thinker) -> bool {
        self.sign_in.as_ref().is_some_and(|s| s.who == who)
    }

    /// The button for one that cannot think yet.
    pub fn mend_word(&self, who: Thinker, standing: Standing) -> &'static str {
        match (standing, who) {
            _ if self.signing(who) || self.pulling(who).is_some() => tr!("Cancel"),
            (Standing::Missing, _) => tr!("Install"),
            (Standing::NoModel, _) => tr!("Download the model"),
            (_, Thinker::Ollama) => tr!("Open"),
            _ => tr!("Sign in"),
        }
    }

    /// What that button does: the page to install from its model, the program itself, or its sign-in in the browser.
    pub fn mend(&mut self, who: Thinker, standing: Standing, ctx: &egui::Context) {
        if self.sample {
            return;
        }
        if let Some(s) = self.sign_in.as_ref().filter(|s| s.who == who) {
            s.cancel.store(true, Ordering::Relaxed);
            return;
        }
        if let Some(p) = self.pull.as_ref().filter(|_| who == Thinker::Ollama) {
            p.going.cancel.store(true, Ordering::Relaxed);
            return;
        }
        self.error = None;
        // it may be ready any moment now
        self.looked = None;
        let link = THINKERS.iter().find(|t| t.0 == who).map_or("", |t| t.2);
        match (standing, who) {
            (Standing::Missing, _) => ctx.open_url(egui::OpenUrl::new_tab(link)),
            (Standing::NoModel, _) => self.pull(ctx),
            (_, Thinker::Ollama) => {
                let opened = if cfg!(target_os = "macos") { Command::new("/usr/bin/open").args(["-a", "Ollama"]).spawn() } else { Command::new("ollama").arg("serve").stdout(Stdio::null()).stderr(Stdio::null()).spawn() };
                self.error = opened.err().map(|e| e.to_string());
            }
            _ => self.sign_in(who, ctx),
        }
    }

    /// The first of the recommended models, into the Ollama of the settings.
    fn pull(&mut self, ctx: &egui::Context) {
        let p = Pull { going: Default::default(), over: Default::default() };
        let (going, over, ctx, url) = (p.going.clone(), p.over.clone(), ctx.clone(), self.brain.ollama());
        std::thread::spawn(move || {
            let r = crate::brain::pull_ollama(&url, OLLAMA_MODELS[0].0, &going);
            *over.lock().unwrap() = Some(r);
            ctx.request_repaint();
        });
        self.pull = Some(p);
    }

    /// Claude Code and Codex sign in by themselves: they open the browser and wait for it.
    fn sign_in(&mut self, who: Thinker, ctx: &egui::Context) {
        const PATIENCE: Duration = Duration::from_secs(600);
        let args: &[&str] = if who == Thinker::Claude { &["auth", "login"] } else { &["login"] };
        let (cancel, over) = (Arc::new(AtomicBool::new(false)), Arc::new(Mutex::new(None)));
        if let Some(s) = &self.sign_in {
            s.cancel.store(true, Ordering::Relaxed);
        }
        self.sign_in = Some(SignIn { who, cancel: cancel.clone(), over: over.clone() });
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let well = crate::cli::find_tool(who.name()).is_some_and(|tool| {
                let mut c = Command::new(&tool);
                c.args(args).env("PATH", crate::cli::path_env(&tool)).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
                crate::cli::user_env(&mut c);
                let Ok(mut child) = c.spawn() else { return false };
                let from = Instant::now();
                loop {
                    match child.try_wait() {
                        Ok(Some(status)) => return status.success(),
                        Ok(None) if !cancel.load(Ordering::Relaxed) && from.elapsed() < PATIENCE => std::thread::sleep(Duration::from_millis(300)),
                        _ => {
                            let _ = child.kill();
                            let _ = child.wait();
                            return false;
                        }
                    }
                }
            });
            *over.lock().unwrap() = Some(well);
            ctx.request_repaint();
        });
    }

    /// The model of the one who thinks. Codex has its own setting for that.
    fn model(&mut self, ui: &Ui, rows: &mut Rows, seen: &Seen) {
        match self.brain.planner {
            Thinker::Claude => {
                let now = self.brain.claude_model;
                let names = ClaudeModel::ALL.map(ClaudeModel::title);
                let at = ClaudeModel::ALL.iter().position(|m| *m == now).unwrap_or(0);
                let hit = rows.row(ui, Row::new(Lead::Icon(Icon::Filters), tr!("Model"), now.about(), Tail::Segments(&names, at)), (true, true)).segment;
                if let Some(k) = hit {
                    self.set(|b| b.claude_model = ClaudeModel::ALL[k]);
                }
            }
            Thinker::Codex => {}
            Thinker::Ollama => {
                let Some(Ok(all)) = &seen.ollama else { return };
                // only a model that takes pictures sees the screen
                let names: Vec<String> = all.iter().filter(|m| m.vision).map(|m| m.name.clone()).collect();
                let now = crate::brain::pick_ollama(all, &self.brain.ollama_model);
                let row = Row::new(Lead::Icon(Icon::Filters), tr!("Model"), tr!("Those that see the screen. Simple commands only"), Tail::Pick(now.as_deref().unwrap_or(tr!("None"))));
                let pressed = rows.row(ui, row, (true, true));
                let at = names.iter().position(|n| Some(n) == now.as_ref());
                if let Some(k) = choices(&pressed, &rows.look, &names, at) {
                    self.set(|b| b.ollama_model = names[k].clone());
                }
            }
        }
    }

    fn connect(&mut self, k: usize, chat: Chat, on: bool) {
        if self.sample {
            return;
        }
        let home: PathBuf = dirs::home_dir().unwrap_or_default();
        let cmd = chat::command();
        self.error = if on { chat.connect(&home, &cmd) } else { chat.disconnect(&home, &cmd) }.err();
        self.chats[k] = chat.state(&home, &cmd);
    }
}

/// How big the model to download is: its description begins with that.
fn size() -> &'static str {
    let (_, en) = OLLAMA_MODELS[0];
    tr!(en).split(", ").next().unwrap_or_default()
}

/// How one of them stands, and that in words.
fn standing(who: Thinker, seen: &Seen) -> (Standing, String) {
    let account = match who {
        Thinker::Claude => &seen.claude,
        Thinker::Codex => &seen.codex,
        Thinker::Ollama => {
            return match &seen.ollama {
                None => (Standing::Looking, tr!("Looking…").into()),
                Some(Err(_)) if seen.ollama_here => (Standing::NotReady, tr!("Not running: open Ollama").into()),
                Some(Err(_)) => (Standing::Missing, tr!("Not found. Free, works on this computer").into()),
                Some(Ok(all)) if !all.iter().any(|m| m.vision) => (Standing::NoModel, trf!("One thing is missing: a model that sees the screen. It is free, {}", size())),
                Some(Ok(all)) => (Standing::Works, trf!("Works · models that see the screen: {}", all.iter().filter(|m| m.vision).count())),
            }
        }
    };
    let Some(a) = account else { return (Standing::Looking, tr!("Looking…").into()) };
    if a.tool.is_none() {
        let words = if who == Thinker::Codex { tr!("Not found. It needs the ChatGPT app or Codex CLI") } else { tr!("Not found") };
        (Standing::Missing, words.into())
    } else if a.logged_in {
        (Standing::Works, trf!("Works · {}", a.instead.as_ref().map_or(a.method_words().to_string(), |m| format!("{} · {}", a.method_words(), m))))
    } else {
        (Standing::NotReady, tr!("Found, but you are not signed in").into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_one_stands_as_it_was_found() {
        assert_eq!(standing(Thinker::Claude, &Seen::default()).0, Standing::Looking);
        let seen = Page::demo("").seen.lock().unwrap().clone();
        assert_eq!([Thinker::Claude, Thinker::Codex, Thinker::Ollama].map(|t| standing(t, &seen).0), [Standing::Works, Standing::NotReady, Standing::Missing]);
    }

    #[test]
    fn ollama_does_not_work_without_a_model() {
        let seen = Page::demo("providers-no-model").seen.lock().unwrap().clone();
        assert_eq!([Thinker::Codex, Thinker::Ollama].map(|t| standing(t, &seen).0), [Standing::Works, Standing::NoModel]);
        assert!(standing(Thinker::Codex, &seen).1.contains("gpt-6.3-astra"));
        assert_eq!(lang::with(true, size), "3,3 ГБ");
        let blind = Seen { ollama: Some(Ok(vec![OllamaModel { name: "llama3:8b".into(), gb: 4.7, vision: false }])), ..Default::default() };
        assert_eq!(standing(Thinker::Ollama, &blind).0, Standing::NoModel);
        let sees = Page::demo("providers-ollama").seen.lock().unwrap().clone();
        assert_eq!(standing(Thinker::Ollama, &sees).0, Standing::Works);
    }
}

/// What the first page asks the window for.
#[derive(PartialEq)]
pub enum Home {
    Stay,
    /// The voice is to be turned on.
    Voice,
}

/// The key held to speak, in a sentence; none where Figaro does not listen.
fn hold_key(sample: bool) -> Option<String> {
    #[cfg(target_os = "macos")]
    return Some(if sample { crate::ear::HoldKey::LEFT_ALT.name() } else { crate::ear::load_key().key.name() });
    #[cfg(target_os = "windows")]
    return Some({
        let _ = sample;
        crate::ear::load_key().name()
    });
    #[allow(unreachable_code)]
    {
        let _ = sample;
        None
    }
}
