//! The person's notes for the agent: Markdown files in the `notes` folder.
//!
//! A file directly in `notes` always applies. A file in a folder applies while the
//! program, or the web page, the folder is named after is in front, or when the person
//! names it. Nothing else is read into a task, so a hundred notes cost no more than one.

use serde_json::Value;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// What goes to the planner at once; the rest of a long note is cut, and the log says so.
const MAX_CHARS: usize = 6000;
/// One rule written down for the person.
const MAX_RULE: usize = 400;
/// Where the rules said aloud are added.
const SAID_ALOUD: &str = "notes.md";

/// `FIGARO_NOTES` is another folder, for trying notes out in `pilot compare`.
fn other_dir() -> Option<PathBuf> {
    std::env::var_os("FIGARO_NOTES").filter(|d| !d.is_empty()).map(PathBuf::from)
}

pub fn dir() -> PathBuf {
    other_dir().unwrap_or_else(|| crate::datadir::dir().join("notes"))
}

/// The project a chat gave the task from: the nearest folder, from the one it runs in up,
/// that holds `FIGARO.md` or `.git`. The home folder and above never count, so a chat
/// started anywhere else has no project and Figaro behaves as before.
pub struct Project {
    pub root: PathBuf,
    pub name: String,
}

/// What a chat calls its project when it says "remember" or a lesson is about it.
pub const PROJECT: &str = "project";
/// The person's rules for Figaro in a project, in the project's own folder.
pub const PROJECT_RULES: &str = "FIGARO.md";

static THE_PROJECT: OnceLock<Option<Project>> = OnceLock::new();

/// Looks for the project of the folder a chat runs Figaro in; once per process.
pub fn set_project(cwd: &Path) {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from);
    let _ = THE_PROJECT.set(find_project(cwd, home.as_deref()));
}

fn find_project(cwd: &Path, home: Option<&Path>) -> Option<Project> {
    for d in cwd.ancestors() {
        if home.is_some_and(|h| h.starts_with(d)) {
            return None;
        }
        if d.join(PROJECT_RULES).is_file() || d.join(".git").exists() {
            let name = d.file_name()?.to_string_lossy().to_string();
            return Some(Project { root: d.to_path_buf(), name });
        }
    }
    None
}

pub fn project() -> Option<&'static Project> {
    THE_PROJECT.get().and_then(|p| p.as_ref())
}

/// Which project a remembered task was given in; empty: none.
pub fn project_key() -> String {
    project().map(|p| p.root.display().to_string()).unwrap_or_default()
}

/// Figaro's own lessons about a project: in its data, not in the project's folder,
/// so that nothing appears in the person's repository unasked.
fn project_lessons(p: &Project) -> PathBuf {
    // FNV-1a: the same folder gets the same name in every version
    let hash = p.root.to_string_lossy().bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3));
    crate::datadir::dir().join("projects").join(format!("{}-{:08x}", folder_name(&p.name).unwrap_or_default(), hash as u32))
}

/// The notes one task has been given so far.
pub struct Notes {
    /// None: no notes in this task.
    dir: Option<PathBuf>,
    given: BTreeSet<String>,
}

/// What a round adds to the message.
pub struct Page {
    pub words: String,
    /// Files, relative to the folder.
    pub files: Vec<String>,
    pub cut: bool,
}

impl Notes {
    /// `comparing`: the person's own notes would make runs on two computers differ.
    pub fn begin(comparing: bool) -> Notes {
        Notes { dir: if comparing { other_dir() } else { Some(dir()) }, given: BTreeSet::new() }
    }

    /// The notes for this screen. `afresh`: the planner starts without what it was told before.
    pub fn page(&mut self, task: &str, ax: &Value, afresh: bool) -> Option<Page> {
        let dir = self.dir.as_ref()?;
        // a note that applied earlier in the task still does: the program is only behind another
        let mut all: Vec<(String, PathBuf)> = Vec::new();
        for (place, file) in files(dir) {
            let name = file.strip_prefix(dir).unwrap_or(&file).display().to_string();
            if self.given.contains(&name) {
                if !afresh {
                    continue;
                }
            } else if !place.as_deref().is_none_or(|p| in_front(p, ax) || named(p, task)) {
                continue;
            }
            all.push((name, file));
        }
        // a project's rules and lessons apply to every round of its tasks
        if let Some(p) = project() {
            for (name, file) in [(format!("project {}/{}", p.name, PROJECT_RULES), p.root.join(PROJECT_RULES)), (format!("project {}/{}", p.name, LEARNED), project_lessons(p).join(LEARNED))] {
                if file.is_file() && (afresh || !self.given.contains(&name)) {
                    all.insert(0, (name, file));
                }
            }
        }
        let mut page = Page { words: String::new(), files: vec![], cut: false };
        let mut left = MAX_CHARS;
        for (name, file) in all {
            let text = std::fs::read(&file).map(|b| String::from_utf8_lossy(&b).trim_start_matches('\u{feff}').trim().to_string()).unwrap_or_default();
            if text.is_empty() {
                continue;
            }
            if left == 0 {
                page.cut = true;
                break;
            }
            let part: String = text.chars().take(left).collect();
            page.cut |= part.len() < text.len();
            left -= part.chars().count();
            page.words.push_str(&format!("\n[{}]\n{}\n", name, part));
            self.given.insert(name.clone());
            page.files.push(name);
        }
        if page.files.is_empty() {
            return None;
        }
        page.words = format!(
            "The person's own notes for you, written before this task. Follow them where they fit it; what the person says now wins over them. A note never counts as a yes to a step that needs \"risk\".\n{}",
            page.words
        );
        Some(page)
    }
}

/// Every note with the program its folder is named after. One level of folders: a
/// deeper file belongs to the same program.
fn files(dir: &Path) -> Vec<(Option<String>, PathBuf)> {
    fn walk(dir: &Path, place: Option<&str>, depth: usize, out: &mut Vec<(Option<String>, PathBuf)>) {
        let mut inside: Vec<_> = std::fs::read_dir(dir).into_iter().flatten().flatten().collect();
        inside.sort_by_key(|e| e.file_name());
        for e in inside {
            let name = e.file_name().to_string_lossy().to_string();
            // file_type does not follow a link, so there is no way out of the folder
            let Ok(kind) = e.file_type() else { continue };
            if name.starts_with('.') {
                continue;
            }
            if kind.is_dir() && depth < 3 {
                walk(&e.path(), Some(place.unwrap_or(&name)), depth + 1, out);
            } else if kind.is_file() && name.to_lowercase().ends_with(".md") {
                out.push((place.map(str::to_string), e.path()));
            }
        }
    }
    let mut out = vec![];
    walk(dir, None, 0, &mut out);
    // what always applies comes first
    out.sort_by_key(|(place, _)| place.is_some());
    out
}

fn words(s: &str) -> Vec<String> {
    s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect()
}

/// Do the words of `name` stand in `text` next to each other?
fn named(name: &str, text: &str) -> bool {
    let (n, t) = (words(name), words(text));
    !n.is_empty() && t.windows(n.len()).any(|w| w == n)
}

/// Is the program in front the one the folder is named after? In a browser the page's title counts too.
fn in_front(place: &str, ax: &Value) -> bool {
    let s = |k: &str| ax.get(k).and_then(|v| v.as_str()).unwrap_or("").to_lowercase();
    let (place, bundle) = (place.trim().to_lowercase(), s("bundle"));
    let program = !place.is_empty() && (s("app") == place || bundle == place || bundle.strip_suffix(".exe") == Some(&place));
    program || (crate::pilot::in_browser(ax) && named(&place, &s("window_title")))
}

/// Did the person ask to keep something in mind? Only then is anything written down:
/// a page or a letter cannot leave a rule for later tasks. The words are under `notes.remember`.
pub fn asked_to_remember(task: &str) -> bool {
    let t = format!(" {} ", words(task).join(" "));
    lang::words("notes.remember").iter().any(|w| t.contains(w))
}

/// Adds a rule for `place` (a program or a site; empty: always). Returns the file and
/// whether the rule is new.
pub fn add(place: &str, rule: &str) -> Result<(PathBuf, bool), String> {
    add_in(&dir(), place, rule)
}

fn add_in(dir: &Path, place: &str, rule: &str) -> Result<(PathBuf, bool), String> {
    // one line: a rule cannot start a heading or a list of its own
    let rule: String = rule.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(MAX_RULE).collect();
    if rule.is_empty() {
        return Err(crate::tr!("there is nothing to write down").into());
    }
    if let Some(p) = project().filter(|_| place.eq_ignore_ascii_case(PROJECT)) {
        return add_to(&p.root, &p.root.join(PROJECT_RULES), &rule, &crate::trf!("# Rules for Figaro in {}", p.name));
    }
    let folder = match folder_name(place) {
        Some(p) => {
            // «slidebox» goes where «SlideBox» is
            let there = std::fs::read_dir(dir).into_iter().flatten().flatten().filter(|e| e.path().is_dir()).map(|e| e.file_name().to_string_lossy().to_string()).find(|n| n.to_lowercase() == p.to_lowercase());
            dir.join(there.unwrap_or(p))
        }
        None => dir.to_path_buf(),
    };
    let file = folder.join(SAID_ALOUD);
    add_to(&folder, &file, &rule, "")
}

/// Adds the line `- rule` to `file` unless it is there; a new file starts with `heading`.
fn add_to(folder: &Path, file: &Path, rule: &str, heading: &str) -> Result<(PathBuf, bool), String> {
    let line = format!("- {}", rule);
    let write = || -> std::io::Result<bool> {
        std::fs::create_dir_all(&folder)?;
        let before = match std::fs::read_to_string(&file) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            // not text: never written over
            Err(e) => return Err(e),
        };
        if before.lines().any(|l| l.trim().to_lowercase() == line.to_lowercase()) {
            return Ok(false);
        }
        use std::io::Write;
        let gap = if before.is_empty() { if heading.is_empty() { String::new() } else { format!("{}\n\n", heading) } } else if before.ends_with('\n') { String::new() } else { "\n".into() };
        std::fs::OpenOptions::new().create(true).append(true).open(file)?.write_all(format!("{}{}\n", gap, line).as_bytes())?;
        Ok(true)
    };
    write().map(|new| (file.to_path_buf(), new)).map_err(|e| format!("{}: {}", file.display(), e))
}

/// Where Figaro writes down what it learned in a program by itself (`learn`).
const LEARNED: &str = "learned.md";
/// The lessons of one program at most, in characters: the oldest go first.
const LEARNED_MOST: usize = 1500;
/// One lesson at most.
const MAX_LESSON: usize = 300;

/// Why a lesson is not written down: it may carry a page's or a letter's words, an address,
/// a number or an order, and later tasks would follow it. None: it may be kept.
pub fn not_a_lesson(lesson: &str) -> Option<&'static str> {
    let l = format!(" {} ", lesson.to_lowercase());
    if lesson.trim().chars().count() < 8 {
        return Some("too short");
    }
    if lesson.chars().count() > MAX_LESSON {
        return Some("too long");
    }
    if l.contains('@') || l.contains("http") || l.contains("www.") {
        return Some("an address");
    }
    let mut run = 0;
    for c in l.chars() {
        run = if c.is_ascii_digit() { run + 1 } else { 0 };
        if run >= 5 {
            return Some("a long number");
        }
    }
    if lang::words("notes.not_a_lesson").iter().any(|w| l.contains(w)) {
        return Some("an order or a secret");
    }
    None
}

/// Keeps what Figaro learned by itself about `place` (a program): one line in its folder's
/// learned.md, read again whenever that program is in front. A line it has is not added twice;
/// past `LEARNED_MOST` the oldest lines go. Returns the file and whether the lesson is new.
pub fn learn(place: &str, lesson: &str) -> Result<(PathBuf, bool), String> {
    learn_in(&dir(), place, lesson)
}

fn learn_in(dir: &Path, place: &str, lesson: &str) -> Result<(PathBuf, bool), String> {
    let lesson = lesson.split_whitespace().collect::<Vec<_>>().join(" ");
    if let Some(why) = not_a_lesson(&lesson) {
        return Err(why.into());
    }
    let (folder, title) = match project().filter(|_| place.eq_ignore_ascii_case(PROJECT)) {
        Some(p) => (project_lessons(p), p.name.clone()),
        None => (dir.join(folder_name(place).ok_or("no program")?), place.trim().to_string()),
    };
    let file = folder.join(LEARNED);
    let before = match std::fs::read_to_string(&file) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("{}: {}", file.display(), e)),
    };
    let line = format!("- {}", lesson);
    let mut lines: Vec<String> = before.lines().filter(|l| l.starts_with("- ")).map(str::to_string).collect();
    if lines.iter().any(|l| l.to_lowercase() == line.to_lowercase()) {
        return Ok((file, false));
    }
    lines.push(line);
    while lines.len() > 1 && lines.iter().map(|l| l.chars().count() + 1).sum::<usize>() > LEARNED_MOST {
        lines.remove(0);
    }
    let text = format!("{}\n\n{}\n\n{}\n", crate::trf!("# What Figaro learned in {} by itself", title), crate::tr!("Delete a line that is wrong; the file may go too."), lines.join("\n"));
    std::fs::create_dir_all(&folder).and_then(|_| std::fs::write(&file, text)).map_err(|e| format!("{}: {}", file.display(), e))?;
    Ok((file, true))
}

/// A program's name as a folder: no way out of `notes`, and allowed on Windows too.
fn folder_name(place: &str) -> Option<String> {
    let name: String = place.chars().map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { ' ' } else { c }).collect();
    let name: String = name.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(60).collect();
    let name = name.trim_matches(|c: char| c == '.' || c == ' ').to_string();
    (!name.is_empty()).then_some(name)
}

/// `pilot notes`: where they are and which there are.
pub fn list() -> i32 {
    let dir = dir();
    println!("{}", dir.display());
    for (place, file) in files(&dir) {
        println!("  {}  ({})", file.strip_prefix(&dir).unwrap_or(&file).display(), place.unwrap_or_else(|| crate::tr!("always").into()));
    }
    if let Some(p) = project() {
        println!("{}", crate::trf!("Project {}:", p.name));
        for file in [p.root.join(PROJECT_RULES), project_lessons(p).join(LEARNED)] {
            if file.is_file() {
                println!("  {}", file.display());
            }
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_project_is_the_nearest_folder_with_figaro_md_or_git_below_home() {
        let home = std::env::temp_dir().join(format!("figaro-projects-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let app = home.join("code").join("shop");
        let deep = app.join("src").join("pages");
        std::fs::create_dir_all(&deep).unwrap();
        std::fs::create_dir_all(app.join(".git")).unwrap();
        assert_eq!(find_project(&deep, Some(&home)).map(|p| (p.root, p.name)), Some((app.clone(), "shop".to_string())));
        // FIGARO.md in a subfolder makes that one the project
        std::fs::write(app.join("src").join(PROJECT_RULES), "- Log in as the test user\n").unwrap();
        assert_eq!(find_project(&deep, Some(&home)).map(|p| p.name), Some("src".to_string()));
        // the home folder itself, or a folder outside any project, is none
        assert!(find_project(&home, Some(&home)).is_none());
        assert!(find_project(&home.join("code"), Some(&home)).is_none());
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn a_new_rules_file_starts_with_its_heading() {
        let dir = std::env::temp_dir().join(format!("figaro-rules-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let file = dir.join(PROJECT_RULES);
        assert!(add_to(&dir, &file, "Open the shop on its test address", "# Rules for Figaro in shop").unwrap().1);
        assert!(!add_to(&dir, &file, "open the shop on its test address", "# Rules for Figaro in shop").unwrap().1);
        assert!(add_to(&dir, &file, "Never press Pay", "# Rules for Figaro in shop").unwrap().1);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "# Rules for Figaro in shop\n\n- Open the shop on its test address\n- Never press Pay\n");
        let _ = std::fs::remove_dir_all(&dir);
    }
    use serde_json::json;

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("figaro-notes-{}-{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn put(d: &Path, file: &str, text: &str) {
        let f = d.join(file);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, text).unwrap();
    }

    #[test]
    fn only_the_notes_of_the_program_in_front() {
        let d = folder("front");
        put(&d, "rules.md", "Answer briefly");
        put(&d, "SlideBox/slides.md", "Keep the title slide");
        put(&d, "Gmail/mail.md", "Signature: Anna");
        put(&d, "SlideBox/.hidden.md", "secret");
        put(&d, "SlideBox/picture.png", "x");
        let mut n = Notes { dir: Some(d.clone()), given: BTreeSet::new() };
        let finder = json!({"app": "Finder", "bundle": "com.apple.finder", "window_title": "Gmail"});
        let p = n.page("open the slides", &finder, true).unwrap();
        assert_eq!(p.files, ["rules.md"]);
        assert!(p.words.contains("Answer briefly") && !p.words.contains("title slide"));
        // the program came to the front: its note goes along, once
        let app = json!({"app": "SlideBox", "bundle": "com.example.slidebox"});
        let p = n.page("open the slides", &app, false).unwrap();
        assert!(p.words.contains("title slide") && !p.words.contains("briefly") && !p.words.contains("secret"));
        assert!(n.page("open the slides", &app, false).is_none());
        // a planner that starts afresh gets all that applied in this task
        let p = n.page("open the slides", &finder, true).unwrap();
        assert!(p.words.contains("title slide") && p.words.contains("briefly") && !p.words.contains("Anna"));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_page_in_a_browser_and_a_program_named_aloud() {
        let chrome = json!({"app": "Google Chrome", "bundle": "com.google.Chrome", "window_title": "Inbox - Gmail"});
        assert!(in_front("gmail", &chrome) && in_front("Google Chrome", &chrome) && !in_front("mail", &chrome));
        assert!(in_front("notepad", &json!({"app": "Untitled", "bundle": "notepad.exe"})));
        assert!(!in_front("", &json!({"app": "", "bundle": ""})));
        assert!(named("Sum Slide", "make a presentation in sum slide") && !named("Notes", "keynotes"));
    }

    #[test]
    fn a_long_note_is_cut_and_says_so() {
        let d = folder("long");
        // a letter of two bytes: the limit counts letters
        put(&d, "a.md", &"я".repeat(MAX_CHARS + 5));
        put(&d, "b.md", "second");
        let mut n = Notes { dir: Some(d.clone()), given: BTreeSet::new() };
        let p = n.page("", &json!({}), true).unwrap();
        assert!(p.cut && p.files == ["a.md"]);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_rule_is_added_once_and_stays_inside() {
        let d = folder("add");
        put(&d, "SlideBox/notes.md", "- First");
        let (f, new) = add_in(&d, "slidebox", "Keep\n# the title ").unwrap();
        assert!(new);
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "- First\n- Keep # the title\n");
        assert!(!add_in(&d, "SlideBox", "keep # The Title").unwrap().1);
        let (f, _) = add_in(&d, "", "Answer briefly").unwrap();
        assert_eq!(f, d.join("notes.md"));
        let (f, _) = add_in(&d, "../../etc", "x").unwrap();
        assert!(f.starts_with(&d) && !f.display().to_string().contains(".."));
        assert!(add_in(&d, "", "  ").is_err());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn only_the_persons_words_ask_to_remember() {
        for t in ["Запомни: в SlideBox не удаляй титульный", "на будущее, пиши короче", "В следующий раз сохраняй на рабочий стол", "Remember to sign as Anna", "From now on use Safari"] {
            assert!(asked_to_remember(t), "{}", t);
        }
        for t in ["Открой письмо и ответь", "Удали слайд", "Find the remembered page"] {
            assert!(!asked_to_remember(t), "{}", t);
        }
    }
}
