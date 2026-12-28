use crate::tr;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

pub const KEPT_FOR: u64 = 7 * 24 * 3600;
pub const PAST_TASKS: usize = 20;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Past {
    pub at: u64,
    pub said: String,
    pub end: String,
    /// The project a chat gave it in; empty: none.
    pub project: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Left {
    pub at: u64,
    pub task: String,
    pub before: String,
    pub start: String,
    pub todo: String,
    pub first_plan: String,
    pub history: Vec<String>,
    pub worked: bool,
    pub warned: bool,
    pub why: String,
    pub done: bool,
    /// The question it stopped on, for the program that gave it: `figaro pilot --answer`.
    pub asked: String,
    /// The project a chat gave it in (`notes::project_key`); empty: none.
    pub project: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Memory {
    pub past: Vec<Past>,
    pub left: Vec<Left>,
    pub running: Option<Left>,
}

static MEMORY: Mutex<Memory> = Mutex::new(Memory { past: Vec::new(), left: Vec::new(), running: None });
static ON_DISK: AtomicBool = AtomicBool::new(false);
static WRITTEN: AtomicBool = AtomicBool::new(false);

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

pub fn since(at: u64) -> u64 {
    now().saturating_sub(at)
}

pub fn ago(at: u64) -> String {
    match since(at) {
        s if s < 120 => format!("{} s ago", s),
        s if s < 2 * 3600 => format!("{} min ago", s / 60),
        s if s < 48 * 3600 => format!("{} h ago", s / 3600),
        s => format!("{} days ago", s / 86400),
    }
}

fn path() -> PathBuf {
    crate::datadir::dir().join("memory.json")
}

fn read(p: &Path) -> Memory {
    std::fs::read_to_string(p).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn write(p: &Path, m: &Memory) -> Result<(), String> {
    let text = serde_json::to_string(m).map_err(|e| e.to_string())?;
    crate::datadir::write_whole(p, text.as_bytes(), true).map_err(|e| e.to_string())
}

pub fn look() -> MutexGuard<'static, Memory> {
    MEMORY.lock().unwrap()
}

pub fn change<T>(f: impl FnOnce(&mut Memory) -> T) -> T {
    let mut m = look();
    if !ON_DISK.load(Ordering::SeqCst) {
        return f(&mut m);
    }
    let p = path();
    fresh(&mut m, &p);
    let out = f(&mut m);
    match write(&p, &m) {
        Ok(()) => WRITTEN.store(true, Ordering::SeqCst),
        Err(e) => eprintln!("The memory of tasks was not written: {}", e),
    }
    out
}

/// What is on disk now: another Figaro (the voice pilot, a task from a chat) may have
/// changed it since, and a change made on an old copy would undo theirs.
fn fresh(m: &mut Memory, p: &Path) {
    if p.exists() {
        *m = read(p);
    } else {
        drop_if_forgotten(m, p);
    }
}

fn drop_if_forgotten(m: &mut Memory, p: &Path) {
    if WRITTEN.load(Ordering::SeqCst) && !p.exists() {
        *m = Memory::default();
        WRITTEN.store(false, Ordering::SeqCst);
    }
}

impl Memory {
    fn wake(&mut self) -> Option<Left> {
        let mut l = self.running.take()?;
        l.why = tr!("Stopped: Figaro was restarted in the middle of it.").into();
        Some(l)
    }

    pub fn drop_old(&mut self) {
        self.past.retain(|p| since(p.at) < KEPT_FOR);
        self.left.retain(|l| since(l.at) < KEPT_FOR);
    }
}

pub fn open() -> Option<Left> {
    ON_DISK.store(true, Ordering::SeqCst);
    WRITTEN.store(path().exists(), Ordering::SeqCst);
    let mut m = read(&path());
    m.drop_old();
    let cut = m.wake();
    *look() = m;
    cut
}

pub fn refresh() {
    if ON_DISK.load(Ordering::SeqCst) {
        fresh(&mut look(), &path());
    }
}

/// The memory on disk for one task from a chat (`--task`, `--answer`): the question it stops
/// on is answered by the next process. A task cut short by a restart stays for the voice pilot.
pub fn attach() {
    ON_DISK.store(true, Ordering::SeqCst);
    WRITTEN.store(path().exists(), Ordering::SeqCst);
    let mut m = read(&path());
    m.drop_old();
    *look() = m;
}

pub fn kept() -> bool {
    path().exists()
}

pub fn forget() -> Result<(), String> {
    match std::fs::remove_file(path()) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_task_cut_by_a_restart_is_found_again() {
        let dir = std::env::temp_dir().join(format!("figaro-memory-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("memory.json");
        let running = Left { at: now(), task: "Check the list".into(), history: vec!["Round 1:".into()], worked: true, ..Left::default() };
        let m = Memory { past: vec![Past { at: now(), said: "Open Notes".into(), end: "done: Opened".into(), ..Past::default() }], running: Some(running), ..Memory::default() };
        write(&p, &m).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&p).unwrap().permissions().mode() & 0o777, 0o600);
        }
        let mut again = read(&p);
        assert_eq!(again, m);
        let cut = again.wake().unwrap();
        assert!(cut.why.starts_with("Stopped") && cut.worked && cut.history.len() == 1);
        assert!(again.wake().is_none() && again.past.len() == 1);
        std::fs::write(&p, "{ half of a fi").unwrap();
        assert_eq!(read(&p), Memory::default());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn what_another_process_kept_is_seen() {
        let dir = std::env::temp_dir().join(format!("figaro-memory-two-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("memory.json");
        let asked = Left { at: now(), task: "Add the city".into(), asked: "Which city?".into(), ..Left::default() };
        write(&p, &Memory { left: vec![asked.clone()], ..Memory::default() }).unwrap();
        let mut here = Memory::default();
        fresh(&mut here, &p);
        assert_eq!(here.left, vec![asked]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn what_was_forgotten_does_not_come_back() {
        let gone = std::env::temp_dir().join(format!("figaro-no-memory-{}.json", std::process::id()));
        let mut m = Memory { past: vec![Past::default()], ..Memory::default() };
        drop_if_forgotten(&mut m, &gone);
        assert_eq!(m.past.len(), 1);
        WRITTEN.store(true, Ordering::SeqCst);
        drop_if_forgotten(&mut m, &gone);
        assert_eq!(m, Memory::default());
    }

    #[test]
    fn what_is_older_than_a_week_goes() {
        let old = now() - KEPT_FOR - 1;
        let mut m = Memory { past: vec![Past { at: old, ..Past::default() }, Past { at: now(), ..Past::default() }], left: vec![Left { at: old, ..Left::default() }], running: None };
        m.drop_old();
        assert_eq!((m.past.len(), m.left.len()), (1, 0));
    }

    #[test]
    fn time_is_told_in_words_that_fit() {
        assert_eq!(ago(now()), "0 s ago");
        assert_eq!(ago(now() - 600), "10 min ago");
        assert_eq!(ago(now() - 5 * 3600), "5 h ago");
        assert_eq!(ago(now() - 3 * 86400), "3 days ago");
    }
}
