//! What Figaro listens for: the words by which it understands what a person says or types,
//! and the names other programs show. These are not translations of the interface: a person
//! may speak any of the languages whatever the interface is in, so a list is the words of
//! every language together.
//!
//! The words are in `words/<code>.json`, one file per language, built into the program:
//!
//! ```json
//! { "yes": ["yes", "ok"], "symbols": { "%": " percent" } }
//! ```
//!
//! A key holds a list of words or a map from one text to another. A language may leave a key
//! out. `words("yes")` is the list of every language; `words_of(lang, "yes")` and
//! `map_of(lang, "symbols")` are one language's, for what depends on the language of the
//! system or of the reply.

use crate::Lang;
use std::collections::HashMap;
use std::sync::OnceLock;

type Lists = HashMap<&'static str, Vec<&'static str>>;
type Maps = HashMap<&'static str, Vec<(&'static str, &'static str)>>;

struct Book {
    /// Per language, in the order of `Lang::ALL`.
    lists: Vec<Lists>,
    maps: Vec<Maps>,
    /// Every language's list together, without repeats.
    all: Lists,
    all_maps: Maps,
}

fn file(lang: Lang) -> &'static str {
    match lang {
        Lang::English => include_str!("../words/en.json"),
        Lang::Russian => include_str!("../words/ru.json"),
        Lang::Spanish => include_str!("../words/es.json"),
        Lang::French => include_str!("../words/fr.json"),
        Lang::Romanian => include_str!("../words/ro.json"),
    }
}

fn keep(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}

fn book() -> &'static Book {
    static BOOK: OnceLock<Book> = OnceLock::new();
    BOOK.get_or_init(|| {
        let mut book = Book { lists: Vec::new(), maps: Vec::new(), all: HashMap::new(), all_maps: HashMap::new() };
        for lang in Lang::ALL {
            let parsed: serde_json::Map<String, serde_json::Value> = serde_json::from_str(file(lang)).unwrap_or_default();
            let (mut lists, mut maps) = (Lists::new(), Maps::new());
            for (key, value) in parsed {
                let key = keep(key);
                match value {
                    serde_json::Value::Array(items) => {
                        let words: Vec<&'static str> = items.into_iter().filter_map(|v| v.as_str().map(|s| keep(s.to_string()))).collect();
                        let all = book.all.entry(key).or_default();
                        for w in &words {
                            if !all.contains(w) {
                                all.push(w);
                            }
                        }
                        lists.insert(key, words);
                    }
                    serde_json::Value::Object(pairs) => {
                        let pairs: Vec<(&'static str, &'static str)> = pairs.into_iter().filter_map(|(k, v)| v.as_str().map(|v| (keep(k), keep(v.to_string())))).collect();
                        book.all_maps.entry(key).or_default().extend(pairs.iter().copied());
                        maps.insert(key, pairs);
                    }
                    _ => {}
                }
            }
            book.lists.push(lists);
            book.maps.push(maps);
        }
        book
    })
}

/// The words of every language under `key`; none if no language has it.
pub fn words(key: &str) -> &'static [&'static str] {
    book().all.get(key).map_or(&[], |v| v.as_slice())
}

/// One language's words under `key`.
pub fn words_of(lang: Lang, key: &str) -> &'static [&'static str] {
    book().lists[lang as usize].get(key).map_or(&[], |v| v.as_slice())
}

/// The pairs of every language under `key`.
pub fn map(key: &str) -> &'static [(&'static str, &'static str)] {
    book().all_maps.get(key).map_or(&[], |v| v.as_slice())
}

/// One language's pairs under `key`.
pub fn map_of(lang: Lang, key: &str) -> &'static [(&'static str, &'static str)] {
    book().maps[lang as usize].get(key).map_or(&[], |v| v.as_slice())
}

/// The value of `from` in one language's map under `key`.
pub fn lookup_in(lang: Lang, key: &str, from: &str) -> Option<&'static str> {
    map_of(lang, key).iter().find(|(k, _)| *k == from).map(|(_, v)| *v)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every file is valid JSON, an object of lists of texts or maps of texts.
    #[test]
    fn the_files_are_read_whole() {
        for lang in Lang::ALL {
            let parsed: serde_json::Value = serde_json::from_str(file(lang)).unwrap_or_else(|e| panic!("words/{}.json: {e}", lang.code()));
            for (key, value) in parsed.as_object().expect("an object") {
                let ok = match value {
                    serde_json::Value::Array(a) => a.iter().all(|v| v.is_string()),
                    serde_json::Value::Object(o) => o.values().all(|v| v.is_string()),
                    _ => false,
                };
                assert!(ok, "words/{}.json: “{key}” must be a list or a map of texts", lang.code());
            }
        }
    }

    /// A list keeps the words of every language, each once.
    #[test]
    fn all_languages_together() {
        let yes = words("yes");
        for lang in Lang::ALL {
            for w in words_of(lang, "yes") {
                assert!(yes.contains(w));
            }
        }
        let mut seen = yes.to_vec();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), yes.len());
        assert!(words("no such key").is_empty());
    }
}
