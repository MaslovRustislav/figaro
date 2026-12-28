//! How Claude Code, Codex or another agent is had to work on this computer from its own chat.
//!
//! Connecting writes a small skill file into the chat's own folder. The skill
//! only says when to use Figaro and where the program is; the instructions come
//! from `figaro engine guide`, so they always match the installed version.

use crate::trf;
use std::path::{Path, PathBuf};

const GUIDE: &str = include_str!("agent_guide.md");
/// Says that the file is ours: only such a file is replaced or removed.
const MARK: &str = "<!-- written by Figaro -->";

fn ours(text: &str) -> bool {
    text.contains(MARK)
}

/// The program as a command in a shell: `figaro` once the shell finds it (see `onpath`),
/// else its whole path.
pub fn command() -> String {
    match crate::onpath::name() {
        Some(name) => name.into(),
        None => format!("\"{}\"", exe().display()),
    }
}

/// The program's file on this computer.
fn exe() -> PathBuf {
    crate::identity::app_bundle()
        .map(|a| a.join("Contents/MacOS/figaro"))
        .filter(|p| p.exists())
        .or_else(|| std::env::current_exe().ok())
        .unwrap_or_else(|| "figaro".into())
}

/// Where the program is, for a chat whose shell does not find `figaro`: found on this
/// computer when asked, with the home folder as `~` (`$HOME` on Windows), so no one's
/// name is in the text.
pub fn full_path() -> String {
    let exe = exe();
    let home = if cfg!(target_os = "windows") { "$HOME" } else { "~" };
    match dirs::home_dir().and_then(|h| exe.strip_prefix(h).ok().map(Path::to_path_buf)) {
        Some(rest) => format!("{}{}{}", home, std::path::MAIN_SEPARATOR, rest.display()),
        None => exe.display().to_string(),
    }
}

/// What an agent has to know, for `engine guide`.
pub fn guide() -> String {
    let open = if cfg!(target_os = "windows") { "start" } else { "open -a Notes, open https://…" };
    GUIDE.replace("{EXE}", &command()).replace("{OPEN}", open)
}

fn skill(cmd: &str) -> String {
    format!(
        "---\nname: figaro\ndescription: Control this computer's screen - see it, click, type and press keys in any app. Use when the person asks to do something in a desktop app or on the screen, to run a scenario of many steps there, or mentions Figaro.\n---\n{MARK}\n\nBefore the first action run this command and follow what it prints:\n\n```\n{cmd} engine guide\n```\n{where_it_is}",
        where_it_is = if cmd == "figaro" { format!("\nIf the shell does not find `figaro`, the program is `{}`.\n", full_path()) } else { String::new() }
    )
}

/// One message that teaches any agent with a shell, without connecting anything: what it can
/// do, how to call the program, and where it is when the shell does not find it.
pub fn message(cmd: &str, path: &str) -> String {
    let where_it_is = if cmd == "figaro" {
        trf!(" If the shell says it does not know `figaro`, call the program by its path: `{}`.", path)
    } else {
        String::new()
    };
    trf!(
        "Figaro is installed on this computer: through it you can see the screen, click, type and press keys in any app, like a person at the keyboard. It is a command in the terminal, not MCP: `{cmd}`.{where_it_is}

1. Before the first task run `{cmd} engine guide` and read what it prints: all the commands, the rules and what to do when a step fails.
2. A task of several steps: hand it over whole, with every part in plain words: `{cmd} pilot --task \"…\"`. Figaro itself looks at the screen, plans and acts, and at the end prints a `task_done` line with `ok` and a `summary`: tell me the summary. Run a long task in the background.
3. A click or two you can do yourself: `{cmd} engine observe` gives a screenshot and the list of controls with their points; `{cmd} engine run -` takes the steps (`click`, `text`, `key`, …) as JSON lines, as the guide shows.
4. If it says a permission is missing, ask me to run `{cmd} allow`.

Do what I ask at once, without waiting for a yes: Figaro itself asks me when a step needs my yes. Never type passwords. If I gave no task, ask what to do.",
        cmd = cmd,
        where_it_is = where_it_is
    )
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Chat {
    Claude,
    Codex,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum State {
    /// The chat's own folder is not there: the program is not used on this computer.
    NoProgram,
    Off,
    On,
    /// Ours, but for a program in another place.
    Old,
    /// Somebody else's skill with the same name.
    Foreign,
}

/// Does a chat know Figaro: its skill is on, or the note was copied once?
pub fn connected(home: &Path, noted: bool) -> bool {
    noted || [Chat::Claude, Chat::Codex].iter().any(|c| matches!(c.state(home, ""), State::On | State::Old))
}

impl Chat {
    pub fn name(self) -> &'static str {
        match self {
            Chat::Claude => "Claude Code",
            Chat::Codex => "Codex",
        }
    }
    fn file(self, home: &Path) -> PathBuf {
        home.join(match self {
            Chat::Claude => ".claude",
            Chat::Codex => ".agents",
        })
        .join("skills/figaro/SKILL.md")
    }
    pub fn state(self, home: &Path, cmd: &str) -> State {
        let used = home.join(match self {
            Chat::Claude => ".claude",
            Chat::Codex => ".codex",
        });
        match std::fs::read_to_string(self.file(home)) {
            Ok(t) if t == skill(cmd) => State::On,
            Ok(t) if ours(&t) => State::Old,
            Ok(_) => State::Foreign,
            Err(_) if used.is_dir() => State::Off,
            Err(_) => State::NoProgram,
        }
    }
    pub fn connect(self, home: &Path, cmd: &str) -> Result<(), String> {
        let f = self.file(home);
        if self.state(home, cmd) == State::Foreign {
            return Err(trf!("{} is someone else's file, so it is left as it is", f.display()));
        }
        let dir = f.parent().expect("a file in a folder");
        std::fs::create_dir_all(dir).and_then(|()| std::fs::write(&f, skill(cmd))).map_err(|e| format!("{}: {}", f.display(), e))
    }
    pub fn disconnect(self, home: &Path, cmd: &str) -> Result<(), String> {
        if !matches!(self.state(home, cmd), State::On | State::Old) {
            return Ok(());
        }
        let f = self.file(home);
        if f.exists() {
            remove(&f)?;
        }
        Ok(())
    }
}

fn remove(f: &Path) -> Result<(), String> {
    std::fs::remove_file(f).map_err(|e| format!("{}: {}", f.display(), e))?;
    // only when nothing else was put there
    let _ = std::fs::remove_dir(f.parent().expect("a file in a folder"));
    Ok(())
}

/// Makes the command `figaro`, then the connected chats learn how to call it now: a skill
/// of ours that names the program otherwise, is written again.
/// Looking at the shell is slow, so it goes on aside.
pub fn bring() {
    std::thread::spawn(|| {
        crate::onpath::install();
        crate::onpath::look();
        let (Some(home), cmd) = (dirs::home_dir(), command()) else { return };
        // a program run from its build folder is not the one to send chats to
        if crate::identity::app_bundle().is_none() && cfg!(target_os = "macos") {
            return;
        }
        bring_in(&home, &cmd);
    });
}

fn bring_in(home: &Path, cmd: &str) {
    for chat in [Chat::Claude, Chat::Codex] {
        if chat.state(home, cmd) == State::Old {
            if let Err(e) = chat.connect(home, cmd) {
                eprintln!("{}: {}", chat.name(), e);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parses(l: &str) {
        let evs = crate::engine::parse_script(l).expect(l);
        match &evs[..] {
            [crate::engine::protocol::Inbound::Ready(s)] => {
                crate::dsl::parse_line(s.cmd.as_deref().expect("do")).expect(l);
            }
            [crate::engine::protocol::Inbound::Start { .. }] => {}
            other => panic!("{}: {:?}", l, other),
        }
    }

    #[test]
    fn what_agents_are_told_parses() {
        let g = guide();
        assert!(!g.contains("{EXE}") && !g.contains("{OPEN}"));
        let steps: Vec<&str> = g.lines().map(str::trim).filter(|l| l.starts_with("{\"op\"")).collect();
        assert_eq!(steps.len(), 3);
        steps.into_iter().for_each(parses);
        // every command of the table, with the ellipsis and key names as written
        let mut seen = 0;
        for row in g.lines().filter(|l| l.starts_with("| `")) {
            for c in row.split('|').nth(1).unwrap().split('`').skip(1).step_by(2) {
                let c = c.replace("X,Y", "10,20");
                crate::dsl::parse_line(&c).expect(&c);
                seen += 1;
            }
        }
        assert_eq!(seen, 12);
    }

    #[test]
    fn connecting_touches_only_our_own_file() {
        let home = std::env::temp_dir().join(format!("figaro-chat-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        for (chat, used) in [(Chat::Claude, ".claude"), (Chat::Codex, ".codex")] {
            assert_eq!(chat.state(&home, "\"a\""), State::NoProgram);
            std::fs::create_dir_all(home.join(used)).unwrap();
            assert_eq!(chat.state(&home, "\"a\""), State::Off);
            assert!(!connected(&home, false) && connected(&home, true));
            chat.connect(&home, "\"a\"").unwrap();
            assert!(connected(&home, false));
            assert_eq!(chat.state(&home, "\"a\""), State::On);
            assert!(std::fs::read_to_string(chat.file(&home)).unwrap().starts_with("---\nname: figaro\n"));
            // the program moved
            assert_eq!(chat.state(&home, "\"b\""), State::Old);
            chat.connect(&home, "\"b\"").unwrap();
            chat.disconnect(&home, "\"b\"").unwrap();
            assert_eq!(chat.state(&home, "\"b\""), State::Off);
            assert!(!chat.file(&home).parent().unwrap().exists());
            chat.connect(&home, "\"a\"").unwrap();
            // the program became the plain command
            bring_in(&home, "figaro");
            assert_eq!(chat.state(&home, "figaro"), State::On);
            chat.disconnect(&home, "figaro").unwrap();
            // the person's own skill of that name stays as it is
            std::fs::create_dir_all(chat.file(&home).parent().unwrap()).unwrap();
            std::fs::write(chat.file(&home), "mine").unwrap();
            assert!(chat.connect(&home, "\"a\"").is_err());
            chat.disconnect(&home, "\"a\"").unwrap();
            assert_eq!(std::fs::read_to_string(chat.file(&home)).unwrap(), "mine");
        }
        let _ = std::fs::remove_dir_all(&home);
    }
}
