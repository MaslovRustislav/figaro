//! The language the program speaks to the person: English, Russian, Spanish, French or Romanian.
//!
//! The code holds only the English text; every other language is a table keyed by it,
//! `tr/ru.json`, `tr/es.json`, `tr/fr.json` and `tr/ro.json`, built into the program:
//!
//! ```
//! use lang::{tr, trf};
//! let n = 3;
//! assert_eq!(tr!("Settings"), "Settings");
//! assert_eq!(trf!("{} left", n), "3 left");
//! ```
//!
//! A text missing from a table is shown in English. `scripts/tr-strings.py` collects the
//! English texts and lists the missing ones.
//!
//! The choice is a one-word file beside the other settings, `language`: `en`, `ru`, `es`, `fr`,
//! `ro`, or none for the system's language. Every process looks at it again once a second, so
//! the window, the ear and the engine change together, without a restart. `FIGARO_LANG` wins
//! over it.

use std::cell::Cell;
use std::collections::HashMap;
use std::fmt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, AtomicU8, Ordering};
use std::sync::OnceLock;
use std::time::Instant;

mod words;
pub use words::{lookup_in, map, map_of, words, words_of};

/// `tr!("English")`: the text the person reads, looked up in the language's table.
#[macro_export]
macro_rules! tr {
    ($en:expr $(,)?) => {
        match $crate::now() {
            $crate::Lang::English => $en,
            other => $crate::Text::local($en, other),
        }
    };
}

/// The same for `format!`: the English pattern, then its arguments. A translated pattern
/// has the same `{}` as the English one, in the same order. A name in the pattern, as in
/// `{why}`, is translated only when it is passed as an argument too: `why = why`.
#[macro_export]
macro_rules! trf {
    ($en:literal $(,)?) => {
        match $crate::now() {
            $crate::Lang::English => format!($en),
            other => $crate::fill(other, $en, format!($en)),
        }
    };
    ($en:literal, $($args:tt)+) => {
        $crate::__trf!([$en] [] $($args)+)
    };
}

/// The arguments of `trf!` one by one, so that each can be marked in the English text.
#[doc(hidden)]
#[macro_export]
macro_rules! __trf {
    ([$en:literal] [$( ($($name:ident)? = $val:expr) )*] $(,)?) => {
        match $crate::now() {
            $crate::Lang::English => format!($en, $($($name =)? $val),*),
            other => $crate::fill(other, $en, format!($en, $($($name =)? $crate::Mark(&$val)),*)),
        }
    };
    ($t:tt [$($done:tt)*] $name:ident = $val:expr $(, $($rest:tt)*)?) => {
        $crate::__trf!($t [$($done)* ($name = $val)] $($($rest)*)?)
    };
    ($t:tt [$($done:tt)*] $val:expr $(, $($rest:tt)*)?) => {
        $crate::__trf!($t [$($done)* (= $val)] $($($rest)*)?)
    };
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    English,
    Russian,
    Spanish,
    French,
    Romanian,
}

impl Lang {
    /// In the order of the picker.
    pub const ALL: [Lang; 5] = [Lang::English, Lang::Russian, Lang::Spanish, Lang::French, Lang::Romanian];

    /// `en`, `ru`, `es`, `fr`, `ro`.
    pub fn code(self) -> &'static str {
        ["en", "ru", "es", "fr", "ro"][self as usize]
    }

    /// Its name in itself: for the picker.
    pub fn name(self) -> &'static str {
        ["English", "Русский", "Español", "Français", "Română"][self as usize]
    }

    /// For speech recognition.
    pub fn locale(self) -> &'static str {
        ["en-US", "ru-RU", "es-ES", "fr-FR", "ro-RO"][self as usize]
    }

    /// `ru-MD`, `fr_FR.UTF-8`, `Español`: by the first two letters.
    pub fn from_tag(tag: &str) -> Option<Lang> {
        let head = tag.trim().to_lowercase();
        let two: String = head.chars().take(2).collect();
        Lang::ALL.into_iter().find(|l| l.code() == two)
    }

    fn table(self) -> Option<&'static HashMap<&'static str, &'static str>> {
        static TABLES: [OnceLock<HashMap<&'static str, &'static str>>; 4] = [OnceLock::new(), OnceLock::new(), OnceLock::new(), OnceLock::new()];
        let (k, json) = match self {
            Lang::English => return None,
            Lang::Russian => (0, include_str!("../tr/ru.json")),
            Lang::Spanish => (1, include_str!("../tr/es.json")),
            Lang::French => (2, include_str!("../tr/fr.json")),
            Lang::Romanian => (3, include_str!("../tr/ro.json")),
        };
        Some(TABLES[k].get_or_init(|| read_table(json)))
    }
}

/// A table once, for the program's life: its texts are leaked so they live as long as it.
fn read_table(json: &str) -> HashMap<&'static str, &'static str> {
    let all: HashMap<String, String> = serde_json::from_str(json).unwrap_or_default();
    let keep = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
    all.into_iter().filter(|(_, v)| !v.is_empty()).map(|(k, v)| (keep(k), keep(v))).collect()
}

/// The translation of an English text, if the language has one.
pub fn lookup(lang: Lang, en: &str) -> Option<&'static str> {
    lang.table()?.get(en).copied()
}

/// What `tr!` can translate: a text, or a list of texts. Anything else stays as it is.
pub trait Text: Sized {
    fn local(self, _lang: Lang) -> Self {
        self
    }
}

impl Text for &str {
    fn local(self, lang: Lang) -> Self {
        lookup(lang, self).unwrap_or(self)
    }
}

impl<const N: usize> Text for [&str; N] {
    fn local(self, lang: Lang) -> Self {
        self.map(|s| s.local(lang))
    }
}

impl Text for String {}

const OPEN: char = '\u{E000}';
const CLOSE: char = '\u{E001}';

/// An argument of `trf!` written between two marks, so it can be found in the English text.
#[doc(hidden)]
pub struct Mark<'a, T: ?Sized>(pub &'a T);

impl<T: fmt::Display + ?Sized> fmt::Display for Mark<'_, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use fmt::Write;
        f.write_char(OPEN)?;
        fmt::Display::fmt(self.0, f)?;
        f.write_char(CLOSE)
    }
}

impl<T: fmt::Debug + ?Sized> fmt::Debug for Mark<'_, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use fmt::Write;
        f.write_char(OPEN)?;
        fmt::Debug::fmt(self.0, f)?;
        f.write_char(CLOSE)
    }
}

/// `trf!` in a language with a table: the translated pattern with the arguments as the
/// English text has them, in the same order; the English text when there is no translation
/// or its `{}` do not match.
#[doc(hidden)]
pub fn fill(lang: Lang, en: &str, marked: String) -> String {
    let mut values = Vec::new();
    let mut rest = marked.as_str();
    while let Some(a) = rest.find(OPEN) {
        let Some(b) = rest[a..].find(CLOSE) else { break };
        values.push(&rest[a + OPEN.len_utf8()..a + b]);
        rest = &rest[a + b + CLOSE.len_utf8()..];
    }
    let plain = || marked.replace([OPEN, CLOSE], "");
    let Some(pattern) = lookup(lang, en) else { return plain() };
    let mut out = String::with_capacity(pattern.len() + marked.len());
    let mut next = values.iter();
    let mut chars = pattern.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '{' if chars.peek() == Some(&'{') => {
                chars.next();
                out.push('{');
            }
            '}' if chars.peek() == Some(&'}') => {
                chars.next();
                out.push('}');
            }
            '{' => {
                if !chars.by_ref().any(|c| c == '}') {
                    return plain();
                }
                let Some(v) = next.next() else { return plain() };
                out.push_str(v);
            }
            c => out.push(c),
        }
    }
    if next.next().is_some() {
        return plain();
    }
    out
}

/// Numbers in the language: `1,5` everywhere but in English.
pub fn decimal(number: String) -> String {
    if now() == Lang::English {
        number
    } else {
        number.replace('.', ",")
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Choice {
    /// The first of the system's languages that the program speaks, English when none.
    System,
    Picked(Lang),
}

static FILE: OnceLock<PathBuf> = OnceLock::new();
static START: OnceLock<Instant> = OnceLock::new();
/// When the file was last looked at, in ms from the start; 0: never.
static LOOKED: AtomicU64 = AtomicU64::new(0);
static NOW: AtomicU8 = AtomicU8::new(0);

thread_local!(static FORCED: Cell<Option<Lang>> = const { Cell::new(None) });

/// Where the choice is kept. Until this is called, as in unit tests, it is English.
pub fn init(file: PathBuf) {
    let _ = FILE.set(file);
}

/// The language the program speaks now.
pub fn now() -> Lang {
    if let Some(forced) = FORCED.get() {
        return forced;
    }
    if FILE.get().is_none() {
        return Lang::English;
    }
    let now = START.get_or_init(Instant::now).elapsed().as_millis() as u64 + 1;
    let looked = LOOKED.load(Ordering::Relaxed);
    if looked == 0 || now.saturating_sub(looked) > 1000 {
        NOW.store(decide() as u8, Ordering::Relaxed);
        LOOKED.store(now, Ordering::Relaxed);
    }
    Lang::ALL[NOW.load(Ordering::Relaxed) as usize % Lang::ALL.len()]
}

pub fn russian() -> bool {
    now() == Lang::Russian
}

/// The language the person picked for the program, by `FIGARO_LANG` or in the settings.
fn picked() -> Choice {
    std::env::var("FIGARO_LANG").ok().map(|v| parse(&v)).filter(|c| *c != Choice::System).unwrap_or_else(choice)
}

/// The same as a locale, for speech recognition; None: as in the system.
pub fn picked_locale() -> Option<&'static str> {
    match picked() {
        Choice::System => None,
        Choice::Picked(l) => Some(l.locale()),
    }
}

fn decide() -> Lang {
    match picked() {
        Choice::Picked(l) => l,
        Choice::System => first_known(&system_languages()),
    }
}

/// The first of the system's languages that the program speaks: “de, ru” is Russian.
fn first_known(all: &[String]) -> Lang {
    all.iter().find_map(|t| Lang::from_tag(t)).unwrap_or(Lang::English)
}

/// What the person chose in the settings.
pub fn choice() -> Choice {
    FILE.get().and_then(|f| std::fs::read_to_string(f).ok()).map(|s| parse(&s)).unwrap_or(Choice::System)
}

pub fn choose(c: Choice) -> std::io::Result<()> {
    let Some(file) = FILE.get() else { return Ok(()) };
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let word = match c {
        Choice::System => "system",
        Choice::Picked(l) => l.code(),
    };
    std::fs::write(file, word)?;
    LOOKED.store(0, Ordering::Relaxed);
    Ok(())
}

fn parse(s: &str) -> Choice {
    Lang::from_tag(s).map_or(Choice::System, Choice::Picked)
}

/// Run `f` in Russian or English on this thread only: for tests and for drawing both.
pub fn with<T>(russian: bool, f: impl FnOnce() -> T) -> T {
    with_lang(if russian { Lang::Russian } else { Lang::English }, f)
}

/// Run `f` in this language on this thread only.
pub fn with_lang<T>(lang: Lang, f: impl FnOnce() -> T) -> T {
    struct Back(Option<Lang>);
    impl Drop for Back {
        fn drop(&mut self) {
            FORCED.set(self.0);
        }
    }
    let _back = Back(FORCED.replace(Some(lang)));
    f()
}

/// The system's own language, whatever the program speaks: for names of its settings.
pub fn system_is_russian() -> bool {
    system_speaks("ru")
}

/// Whether the system's first language is this one (`ro`, `ru`): its own voice then reads it well.
pub fn system_speaks(code: &str) -> bool {
    system_language().as_deref().and_then(Lang::from_tag).is_some_and(|l| l.code() == code)
}

/// The system's first language.
fn system_language() -> Option<String> {
    system_languages().first().cloned()
}

/// The system's languages in the order the person put them, read once.
pub fn system_languages() -> Vec<String> {
    static SYSTEM: OnceLock<Vec<String>> = OnceLock::new();
    SYSTEM.get_or_init(read_system_languages).clone()
}

#[cfg(target_os = "macos")]
fn read_system_languages() -> Vec<String> {
    use std::ffi::{c_char, c_void, CStr};
    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFLocaleCopyPreferredLanguages() -> *const c_void;
        fn CFArrayGetCount(array: *const c_void) -> isize;
        fn CFArrayGetValueAtIndex(array: *const c_void, i: isize) -> *const c_void;
        fn CFStringGetCString(s: *const c_void, buffer: *mut c_char, size: isize, encoding: u32) -> u8;
        fn CFRelease(v: *const c_void);
    }
    const UTF8: u32 = 0x0800_0100;
    // SAFETY: the array is ours (Copy rule) and released once; its strings are borrowed
    // from it and read before that; the buffer's real size is passed.
    unsafe {
        let all = CFLocaleCopyPreferredLanguages();
        if all.is_null() {
            return Vec::new();
        }
        let mut out = Vec::new();
        for k in 0..CFArrayGetCount(all) {
            let mut buffer = [0 as c_char; 64];
            if CFStringGetCString(CFArrayGetValueAtIndex(all, k), buffer.as_mut_ptr(), buffer.len() as isize, UTF8) != 0 {
                out.push(CStr::from_ptr(buffer.as_ptr()).to_string_lossy().into_owned());
            }
        }
        CFRelease(all);
        out
    }
}

#[cfg(windows)]
fn read_system_languages() -> Vec<String> {
    read_system_language().into_iter().collect()
}

#[cfg(windows)]
fn read_system_language() -> Option<String> {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetUserDefaultUILanguage() -> u16;
    }
    // SAFETY: takes nothing and returns a number.
    tag_of(unsafe { GetUserDefaultUILanguage() })
}

/// The tag of a Windows language number, such as “en-US”, also of a language the program does not speak.
#[cfg(windows)]
fn tag_of(id: u16) -> Option<String> {
    #[link(name = "kernel32")]
    extern "system" {
        fn LCIDToLocaleName(locale: u32, name: *mut u16, size: i32, flags: u32) -> i32;
    }
    let mut name = [0u16; 85];
    // SAFETY: writes no more than the size passed and returns how much with the closing zero, or 0.
    let n = unsafe { LCIDToLocaleName(id.into(), name.as_mut_ptr(), name.len() as i32, 0) };
    (n > 1).then(|| String::from_utf16_lossy(&name[..n as usize - 1]))
}

/// The languages of the keyboard layouts: who types in a language speaks it too, though
/// Windows itself may be in English.
#[cfg(windows)]
pub fn typed_languages() -> Vec<String> {
    #[link(name = "user32")]
    extern "system" {
        fn GetKeyboardLayoutList(size: i32, list: *mut *mut std::ffi::c_void) -> i32;
    }
    let mut all = [std::ptr::null_mut(); 32];
    // SAFETY: writes no more handles than the size passed and returns how many.
    let n = unsafe { GetKeyboardLayoutList(all.len() as i32, all.as_mut_ptr()) };
    // the low half of a handle is the language's number
    all[..(n.max(0) as usize).min(all.len())].iter().filter_map(|h| tag_of(*h as usize as u16)).collect()
}

#[cfg(not(any(target_os = "macos", windows)))]
fn read_system_languages() -> Vec<String> {
    let list = std::env::var("LANGUAGE").ok().filter(|v| !v.is_empty());
    let one = std::env::var("LC_ALL").or_else(|_| std::env::var("LANG")).ok();
    list.map(|v| v.split(':').map(String::from).collect()).or(one.map(|v| vec![v])).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn english_and_the_way_back() {
        let n = 2;
        let said = || (tr!("Done"), trf!("{} of {}", n, 5), trf!("{n} left"));
        assert_eq!(said(), ("Done", "2 of 5".into(), "2 left".into()));
        let ru = with(true, said);
        assert_eq!(ru.0, lookup(Lang::Russian, "Done").unwrap());
        assert_ne!(ru.1, "2 of 5");
        assert_eq!(said().0, "Done");
    }

    #[test]
    fn what_is_in_the_file() {
        let p = |l| Choice::Picked(l);
        assert_eq!(
            [parse("ru\n"), parse("ru-MD"), parse("EN"), parse("system"), parse(""), parse("fr_FR.UTF-8"), parse("es"), parse("ro-RO")],
            [p(Lang::Russian), p(Lang::Russian), p(Lang::English), Choice::System, Choice::System, p(Lang::French), p(Lang::Spanish), p(Lang::Romanian)]
        );
        #[cfg(target_os = "macos")]
        assert!(!read_system_languages().is_empty());
    }

    #[test]
    fn the_first_language_it_speaks() {
        let all = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(first_known(&all(&["de-DE", "ru-RU", "en-US"])), Lang::Russian);
        assert_eq!(first_known(&all(&["en-GB", "ru"])), Lang::English);
        assert_eq!(first_known(&all(&["ja", "zh-Hans"])), Lang::English);
        assert_eq!(first_known(&[]), Lang::English);
    }

    #[test]
    fn the_arguments_are_marked_as_formatted() {
        let marked = format!("{} of {:>4.1}", Mark(&"a"), Mark(&2.25));
        assert_eq!(marked, "\u{E000}a\u{E001} of \u{E000} 2.2\u{E001}");
        // no table for English: the English text, without the marks
        assert_eq!(super::fill(Lang::English, "{} of {}", marked), "a of  2.2");
    }

    #[test]
    fn the_tables_are_read_and_used() {
        for l in [Lang::Russian, Lang::Spanish, Lang::French, Lang::Romanian] {
            let t = l.table().unwrap();
            assert!(t.len() > 1000, "{:?}: {} lines", l, t.len());
            // only plain places: a 7 is not put into «{:.1}»
            let some = t.iter().find(|(en, _)| en.contains("{}") && !en.contains("{}{}") && en.matches('{').count() == en.matches("{}").count()).map(|(en, tr)| (*en, *tr)).unwrap();
            let marked = some.0.replace("{}", &format!("{OPEN}7{CLOSE}"));
            assert_eq!(fill(l, some.0, marked), some.1.replace("{}", "7"));
        }
        assert_ne!(with_lang(Lang::French, || tr!("Language")), "Language");
        assert_eq!(with_lang(Lang::French, || tr!("not in any table")), "not in any table");
        let n = 3;
        assert_eq!(with_lang(Lang::Spanish, || trf!("not in any {} table", n)), "not in any 3 table");
        // texts of the program: a format, a name, a list in `tr!`
        let fr = |en| lookup(Lang::French, en).unwrap();
        let at = with_lang(Lang::French, || trf!("“{}” is at {:.1}, not {}", "Volume", 2.25, 3));
        let put = |pattern: &str, values: &[&str]| {
            let (mut out, mut rest) = (String::new(), pattern);
            for v in values {
                let (head, tail) = rest.split_once('{').unwrap();
                out += head;
                out += v;
                rest = tail.split_once('}').unwrap().1;
            }
            out + rest
        };
        assert_eq!(at, put(fr("“{}” is at {:.1}, not {}"), &["Volume", "2.2", "3"]));
        let e = "boom";
        assert_eq!(with_lang(Lang::French, || trf!("The sound was not played: {e}", e = e)), put(fr("The sound was not played: {e}"), &["boom"]));
        assert_eq!(with_lang(Lang::Romanian, || tr!(["Sun", "Mon"])), [lookup(Lang::Romanian, "Sun").unwrap(), lookup(Lang::Romanian, "Mon").unwrap()]);
    }

    /// Every translation has the same `{…}` as its English text, in the same order.
    #[test]
    fn the_same_places_for_the_arguments() {
        let places = |s: &str| {
            let s = s.replace("{{", "").replace("}}", "");
            s.match_indices('{').filter_map(|(i, _)| s[i..].find('}').map(|j| s[i..i + j + 1].to_string())).collect::<Vec<_>>()
        };
        let mut bad = Vec::new();
        for l in [Lang::Russian, Lang::Spanish, Lang::French, Lang::Romanian] {
            for (en, tr) in l.table().unwrap() {
                if places(en) != places(tr) {
                    bad.push(format!("{}: {:?} -> {:?}", l.code(), en, tr));
                }
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }
}
