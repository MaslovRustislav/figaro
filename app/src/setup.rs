//! What the first set-up left behind (`setup.json`): whether it is over, whether the person
//! wants the voice, the step they were on and whether they chose the AI. And the page the menu bar asked the window to open.

use crate::engine::daemon::support_dir;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
#[cfg(any(target_os = "macos", target_os = "windows"))]
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Setup {
    pub done: bool,
    /// Voice commands: without them only a chat gives him work.
    pub voice: bool,
    /// The step the set-up was on when it was left: a reopened program goes on from there.
    pub stage: Stage,
    /// The person pressed an AI in the set-up: a `brain.json` written by the menu or the settings is no choice.
    pub brain: bool,
    /// The note for a chat was copied: a chat may work with Figaro without its skill.
    pub chat: bool,
}

/// The steps of the set-up, in their order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Stage {
    #[default]
    Hello,
    Brain,
    Access,
    /// The names in quotes are what older versions wrote.
    #[serde(alias = "voice")]
    Key,
    Stop,
    #[serde(alias = "try")]
    Ready,
}

impl Default for Setup {
    fn default() -> Setup {
        Setup { done: false, voice: true, stage: Stage::Hello, brain: false, chat: false }
    }
}

fn path() -> PathBuf {
    support_dir().join("setup.json")
}

/// The file, or what its absence means: whoever has settings already was here before
/// there was a first set-up, and is not asked again.
fn read(file: Option<&str>, had_settings: bool) -> Setup {
    match file.and_then(|t| serde_json::from_str(t).ok()) {
        Some(s) => s,
        None => Setup { done: had_settings, ..Default::default() },
    }
}

impl Setup {
    pub fn load() -> Setup {
        let old = ["brain.json", "engine-settings.json", "dictation/dictation.json"].iter().any(|f| support_dir().join(f).exists());
        read(std::fs::read_to_string(path()).ok().as_deref(), old)
    }

    pub fn save(self) -> Result<(), String> {
        let p = path();
        std::fs::create_dir_all(support_dir()).map_err(|e| e.to_string())?;
        let text = serde_json::to_string(&self).map_err(|e| e.to_string())?;
        crate::datadir::write_whole(&p, text.as_bytes(), false).map_err(|e| format!("{}: {}", p.display(), e))
    }
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn asked_path() -> PathBuf {
    support_dir().join("open-settings")
}

/// A page of the window the menu bar or the clock asks for: they are another process.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Asked {
    Settings,
    /// “Send diagnostics”, open to add a few words.
    Report,
}

/// “Settings…” in the menu bar or by the clock: the window opens them.
#[cfg(any(target_os = "macos", target_os = "windows"))]
pub fn ask_settings() {
    ask(Asked::Settings);
}

/// “Send a report” in the menu bar or by the clock: the window opens it.
#[cfg(any(target_os = "macos", target_os = "windows"))]
pub fn ask_report() {
    ask(Asked::Report);
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn ask(what: Asked) {
    let word = if what == Asked::Report { "report" } else { "" };
    if let Err(e) = std::fs::write(asked_path(), word) {
        eprintln!("menu: {}", e);
    }
}

/// What was asked for just now; says so once.
#[cfg(any(target_os = "macos", target_os = "windows"))]
pub fn asked() -> Option<Asked> {
    let p = asked_path();
    let made = std::fs::metadata(&p).and_then(|m| m.modified()).ok()?;
    let word = std::fs::read_to_string(&p).unwrap_or_default();
    let _ = std::fs::remove_file(&p);
    made.elapsed().is_ok_and(|d| d < Duration::from_secs(20)).then_some(if word.trim() == "report" { Asked::Report } else { Asked::Settings })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_new_person_is_set_up() {
        assert_eq!(read(None, false), Setup::default());
        assert_eq!(read(None, true), Setup { done: true, ..Setup::default() });
        // left in the middle: the settings saved on the way do not count as the end
        assert!(!read(Some(r#"{"done":false}"#), true).done);
        assert_eq!(read(Some(r#"{"done":true,"voice":false}"#), true), Setup { done: true, voice: false, stage: Stage::Hello, brain: false, chat: false });
    }

    #[test]
    fn the_ai_is_chosen_only_by_the_person() {
        assert!(!read(Some(r#"{"done":false,"stage":"brain"}"#), true).brain);
        let s = Setup { stage: Stage::Key, brain: true, ..Setup::default() };
        assert_eq!(read(Some(&serde_json::to_string(&s).unwrap()), false), s);
    }

    #[test]
    fn the_step_left_is_kept() {
        let s = Setup { stage: Stage::Access, ..Setup::default() };
        let text = serde_json::to_string(&s).unwrap();
        assert!(text.contains(r#""stage":"access""#), "{text}");
        assert_eq!(read(Some(&text), false), s);
        // a file of an older version, with a step and a mark that are no more
        let old = read(Some(r#"{"done":true,"voice":false,"stage":"try","brain":true,"how":true}"#), false);
        assert_eq!(old, Setup { done: true, voice: false, stage: Stage::Ready, brain: true, chat: false });
    }
}
