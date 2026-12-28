//! “Access”: what macOS has to allow, one by one, and what leaves this computer.
use super::art::Icon;
#[cfg(target_os = "macos")]
use super::engine::Engine;
use super::kit::{Lead, Row, Rows, Tail};
#[cfg(target_os = "macos")]
use super::look::WARN;
#[cfg(target_os = "macos")]
use crate::allow::List;
use crate::brain::{Brain, Thinker};
#[cfg(target_os = "macos")]
use crate::home::Live;
use crate::{tr, trf};
#[cfg(target_os = "macos")]
use dictation::mac::{permissions, speech};
use eframe::egui::Ui;

#[cfg(target_os = "macos")]
pub struct Page {
    /// Started from a terminal: macOS asks for the terminal's permissions then.
    from_terminal: bool,
    sample: bool,
}

#[cfg(target_os = "macos")]
/// macOS asks once; after a “no” only System Settings can change it.
pub fn ask_microphone() {
    if permissions::microphone() != permissions::Access::NotAsked || permissions::ask_microphone().is_err() {
        crate::desktop::open_privacy_settings("Privacy_Microphone");
    }
}

#[cfg(target_os = "macos")]
pub fn ask_speech() {
    if speech::authorization() != permissions::Access::NotAsked || speech::ask_authorization().is_err() {
        crate::desktop::open_privacy_settings("Privacy_SpeechRecognition");
    }
}

#[cfg(target_os = "macos")]
impl Page {
    pub fn new() -> Page {
        Page { from_terminal: crate::identity::responsible_pid().is_none_or(|p| p != std::process::id() as i32), sample: false }
    }

    pub fn demo() -> Page {
        Page { from_terminal: false, sample: true }
    }

    pub fn show(&mut self, ui: &mut Ui, rows: &mut Rows, live: &Live, engine: &Engine, brain: &Brain) {
        let n = &live.needs;
        rows.caption(ui, tr!("What macOS has to allow"));
        let apple = self.sample || crate::ear::by_apple(&crate::ear::load_key());
        let mut all: Vec<(Icon, &str, &str, bool, fn())> = vec![(Icon::Mic, tr!("Microphone"), tr!("To hear you while the key is held"), n.microphone, ask_microphone)];
        if apple {
            all.push((Icon::Chats, tr!("Speech Recognition"), tr!("To turn speech into text on this Mac"), n.speech, ask_speech));
        }
        all.push((Icon::Tool, tr!("Accessibility"), tr!("To feel the voice key, click and type"), n.accessibility, || super::beside::ask(List::Accessibility)));
        all.push((Icon::Screen, tr!("Screen & System Audio Recording"), tr!("To see what is on the screen"), n.screen, || super::beside::ask(List::Screen)));
        let last = all.len() - 1;
        for (k, (icon, name, why, given, ask)) in all.into_iter().enumerate() {
            let tail = match given {
                _ if !live.checked => Tail::Value(tr!("Checking…")),
                true => Tail::Used(tr!("Allowed")),
                false => Tail::Button(tr!("Allow")),
            };
            if rows.row(ui, Row::new(Lead::Icon(icon), name, why, tail), (k == 0, k == last)).row && !self.sample {
                ask();
            }
        }
        if crate::allow::apart() && !self.sample {
            rows.note_in(ui, tr!("Figaro is opened from Downloads, so macOS may not keep its permissions. Move it to Applications, open it from there and allow again."), WARN);
        }
        if self.from_terminal {
            rows.note_in(ui, tr!("This window was started from a terminal, so macOS may look at the terminal's permissions. Open Figaro from Finder."), WARN);
        }
        if engine.late(n) {
            rows.gap();
            let restart = Row::new(Lead::Mark(Icon::Update, WARN), tr!("Restart needed"), tr!("Figaro was awake before you gave the permission and does not know about it yet"), Tail::Button(tr!("Restart")));
            if rows.row(ui, restart, (true, true)).row {
                engine.send("restart", ui.ctx());
            }
        }
        leaves(ui, rows, brain);
    }
}

/// Whether what is at this address is this very computer.
fn here(url: &str) -> bool {
    let host = url.split("://").last().unwrap_or("").split('/').next().unwrap_or("");
    let name = if host.starts_with('[') { host.split(']').next().unwrap_or("") } else { host.split(':').next().unwrap_or("") };
    matches!(name, "localhost" | "127.0.0.1" | "[::1")
}

/// What leaves this computer, and where it goes.
pub fn leaves(ui: &Ui, rows: &mut Rows, brain: &Brain) {
    let mac = cfg!(target_os = "macos");
    rows.caption(ui, tr!("What leaves this computer"));
    let local = brain.planner == Thinker::Ollama && here(&brain.ollama());
    let mut screen = match (local, mac) {
        (true, _) => tr!("Stay here: the model works on this computer. During a task from a chat that chat sees them").to_string(),
        (false, true) => trf!("Go to the one who thinks, only during a task. For the voice it is {}, for a chat the chat itself", brain.title()),
        (false, false) => tr!("Go to the one who thinks, only during a task. For a chat it is the chat itself").into(),
    };
    let server = brain.server().is_some();
    if server && brain.ground_with_gpu {
        screen += tr!(". Your own server looks for buttons on them too");
    }
    let mut all = vec![(Icon::Screen, tr!("Screenshots"), screen.as_str())];
    if mac {
        all.push((Icon::Mic, tr!("Your voice"), tr!("Stays here: speech is recognized on this Mac")));
    }
    if let Some(s) = brain.speech().filter(|_| brain.speak) {
        let where_to = if s.ours { tr!("Goes to your own server, which speaks them") } else { tr!("Goes to the service that speaks them, chosen under Spoken answers") };
        all.push((Icon::Server, tr!("The text of the answers"), where_to));
    }
    let asked = if mac { tr!("figaro.md is asked a few times a day for the latest version. Nothing about you is sent") } else { tr!("figaro.md is asked for the latest version when you open the page Updates. Nothing about you is sent") };
    all.push((Icon::Update, tr!("Update check"), asked));
    let last = all.len() - 1;
    for (k, (icon, name, what)) in all.into_iter().enumerate() {
        rows.row(ui, Row::new(Lead::Icon(icon), name, what, Tail::None), (k == 0, k == last));
    }
    if !mac {
        rows.note(ui, tr!("Windows asks for nothing to see the screen, click and type. For the voice it has to let programs use the microphone: see Dictation."));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn another_computer_is_not_this_one() {
        for u in ["http://127.0.0.1:11434", "http://localhost:11434/v1", "localhost", "http://[::1]:11434"] {
            assert!(super::here(u), "{u}");
        }
        for u in ["http://192.168.1.5:11434", "https://localhost.example.com", "https://gpu.example.com/localhost"] {
            assert!(!super::here(u), "{u}");
        }
    }
}
