//! Passwords Figaro types, kept out of the logs: any with full access (`forbidden::open`),
//! in the careful mode only the one it makes up for a new account.
//!
//! The planner writes one between marks: `text <password>…</password>`. Only the engine takes
//! the marks off, at the moment of typing; the pilot's log, the engine's journal, the memory of
//! tasks and the reports keep them with the inside hidden. For a new account the inside is the
//! word `new`: the engine makes the password up itself and keeps it in a file that is the
//! person's, so not even the planner knows it. One for the whole machine: the second field of a
//! form and a later sign-in take the same.
use crate::dsl::{Command, To};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const OPEN: &str = "<password>";
const CLOSE: &str = "</password>";
const NEW: &str = "new";
const HIDDEN: &str = "[hidden]";

/// Passwords this process has met, hidden also where they stand without marks.
static MET: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// Shorter ones are too likely to be a part of other words.
const WORTH_HIDING: usize = 6;

/// This text is a password: hide it from now on.
pub fn met(password: &str) {
    let mut all = MET.lock().unwrap_or_else(|e| e.into_inner());
    if password.chars().count() >= WORTH_HIDING && !all.iter().any(|p| p == password) {
        all.push(password.into());
    }
}

/// Each marked piece of `text` through `f`, the rest as it is. A mark never closed runs to the end.
fn marked(text: &str, f: &mut dyn FnMut(&str) -> Result<String, String>) -> Result<String, String> {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, after)) = rest.split_once(OPEN) {
        let (inside, tail) = after.split_once(CLOSE).unwrap_or((after, ""));
        out.push_str(before);
        out.push_str(&f(inside)?);
        rest = tail;
    }
    out.push_str(rest);
    Ok(out)
}

pub fn has_marks(text: &str) -> bool {
    text.contains(OPEN)
}

/// Every marked piece asks for the made-up password: such a step may be typed on any computer,
/// since that password is no secret the person had, and nobody but the file knows it.
pub fn only_new(text: &str) -> bool {
    let mut all_new = true;
    let _ = marked(text, &mut |p| {
        all_new &= p == NEW;
        Ok(String::new())
    });
    has_marks(text) && all_new
}

/// Whether this text may go into a password field: anything with full access, in the careful
/// mode only the password Figaro made up for a new account.
pub fn may_type(text: &str) -> bool {
    crate::forbidden::open() || is_made_up(text)
}

fn is_made_up(text: &str) -> bool {
    let t = text.trim_end_matches('\n');
    !t.is_empty() && saved().is_some_and(|p| p == t)
}

/// The text for a log: no password in it.
pub fn mask(text: &str) -> String {
    let hidden = marked(text, &mut |p| {
        if p != NEW && p != HIDDEN {
            met(p);
        }
        Ok(format!("{OPEN}{}{CLOSE}", if p == NEW { NEW } else { HIDDEN }))
    });
    let mut t = hidden.unwrap_or_default();
    for p in MET.lock().unwrap_or_else(|e| e.into_inner()).iter() {
        if t.contains(p.as_str()) {
            t = t.replace(p.as_str(), HIDDEN);
        }
    }
    t
}

/// The text for the person's eyes: dots where a password is.
pub fn dots(text: &str) -> String {
    marked(text, &mut |_| Ok("••••••••".into())).unwrap_or_default()
}

/// `mask` for every text of an event.
pub fn mask_all(v: &mut Value) {
    match v {
        Value::String(s) => *s = mask(s),
        Value::Array(a) => a.iter_mut().for_each(mask_all),
        Value::Object(o) => o.values_mut().for_each(mask_all),
        _ => {}
    }
}

/// What to type: the marks off, a new password from the file.
pub fn reveal(cmd: Command) -> Result<Command, String> {
    reveal_from(cmd, &path())
}

fn reveal_from(cmd: Command, file: &Path) -> Result<Command, String> {
    let bare = |t: String| {
        marked(&t, &mut |p| {
            let p = match p {
                NEW => made_up(file)?,
                HIDDEN => return Err("This password is hidden in the notes of the earlier rounds: write it again as the person gave it, or «new» for a made-up one.".into()),
                p => p.to_string(),
            };
            met(&p);
            Ok(p)
        })
    };
    Ok(match cmd {
        Command::Text(t) => Command::Text(bare(t)?),
        Command::Set { x, y, to: To::Text(t) } => Command::Set { x, y, to: To::Text(bare(t)?) },
        c => c,
    })
}

/// The file with the made-up password: for the person, never for a log or a report.
pub fn path() -> PathBuf {
    crate::datadir::dir().join("test-password.txt")
}

/// The one made up before, if any.
pub fn saved() -> Option<String> {
    read(&path())
}

fn read(file: &Path) -> Option<String> {
    std::fs::read_to_string(file).ok().map(|t| t.trim().to_string()).filter(|t| !t.is_empty())
}

fn made_up(file: &Path) -> Result<String, String> {
    if let Some(p) = read(file) {
        return Ok(p);
    }
    let p = generate();
    crate::datadir::write_whole(file, p.as_bytes(), true).map_err(|e| format!("The new password was not typed: {} cannot be written: {}", file.display(), e))?;
    Ok(p)
}

/// Sixteen characters with every kind a sign-up form asks for, none that look alike. The
/// randomness is the system's: the standard library takes the keys of its hashes from there.
fn generate() -> String {
    use std::hash::{BuildHasher, Hasher};
    const KINDS: [&[u8]; 4] = [b"ABCDEFGHJKLMNPQRSTUVWXYZ", b"abcdefghijkmnpqrstuvwxyz", b"23456789", b"!-_"];
    let keys = std::collections::hash_map::RandomState::new();
    (0..16u64)
        .map(|i| {
            let mut h = keys.build_hasher();
            h.write_u64(i);
            let kind = KINDS[match i { 0 => 0, 1 => 1, 2 => 2, 3 => 3, i => (i % 3) as usize }];
            kind[(h.finish() % kind.len() as u64) as usize] as char
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_made_up_password_goes_anywhere() {
        assert!(only_new("text <password>new</password>"));
        assert!(only_new("set 1,2 to <password>new</password>"));
        assert!(only_new("text anna\t<password>new</password>\t<password>new</password>"));
        assert!(!only_new("text <password>hunter22</password>"));
        assert!(!only_new("text <password>new</password> <password>hunter22</password>"));
        assert!(!only_new("text new"));
    }

    #[test]
    fn a_marked_password_is_hidden_and_then_hidden_everywhere() {
        assert_eq!(mask("text <password>Blue-Whale-7</password>\\n"), "text <password>[hidden]</password>\\n");
        // the planner says it in its last line, without the marks
        assert_eq!(mask("Signed in with Blue-Whale-7."), "Signed in with [hidden].");
        assert_eq!(mask("set 1,2 to <password>new</password>"), "set 1,2 to <password>new</password>");
        // a reply cut in the middle
        assert_eq!(mask("text <password>Half-Of-It"), "text <password>[hidden]</password>");
        assert_eq!(dots("text <password>new</password>"), "text ••••••••");
        assert_eq!(mask("Nothing to hide"), "Nothing to hide");
        let mut v = serde_json::json!({"do": ["text <password>Grey-Heron-9</password>"], "n": 1, "event": {"message": "typed Grey-Heron-9"}});
        mask_all(&mut v);
        assert!(!v.to_string().contains("Heron"), "{v}");
    }

    #[test]
    fn a_new_password_is_made_once_and_typed_without_the_marks() {
        let dir = std::env::temp_dir().join(format!("figaro-secret-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("p.txt");
        let typed = |t: &str| match reveal_from(Command::Text(t.into()), &file) {
            Ok(Command::Text(t)) => Ok(t),
            Ok(c) => panic!("{c:?}"),
            Err(e) => Err(e),
        };
        let p = typed("<password>new</password>").unwrap();
        assert_eq!(p.len(), 16);
        for kind in [char::is_uppercase as fn(char) -> bool, char::is_lowercase, |c| c.is_ascii_digit(), |c| c.is_ascii_punctuation()] {
            assert!(p.chars().any(kind));
        }
        assert_eq!(typed("anna\t<password>new</password>\t<password>new</password>").unwrap(), format!("anna\t{p}\t{p}"));
        assert_eq!(typed("<password>Given-By-Them</password>").unwrap(), "Given-By-Them");
        assert_eq!(typed("plain").unwrap(), "plain");
        assert!(typed("<password>[hidden]</password>").is_err());
        assert_eq!(mask(&format!("typed {p}")), "typed [hidden]");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
        }
        std::fs::remove_dir_all(&dir).unwrap();
        assert_ne!(generate(), generate());
    }
}
