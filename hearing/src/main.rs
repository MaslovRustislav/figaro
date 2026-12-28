//! figaro-hear: speech to text for the program that starts it.
//! Copyright 2026 The Figaro authors. GPL-3.0-or-later, see LICENSE.
//!
//! It answers questions from standard input one by one until the input is closed. A question is
//! lines, an empty line and the sound:
//!
//! ```text
//! vad PATH            the voice detector
//! lid PATH            what tells a language by the sound; may be left out
//! lang CODE PATH      a language the phrase may be in and its model; the likelier one first
//! word CODE TEXT      a short command that is often said in this language
//! name TEXT           a name or a rare word to expect
//! samples N
//!
//! N samples: 16,000 a second, one channel, 32-bit float, little-endian
//! ```
//!
//! The answer is a line and as many bytes of UTF-8 as it says: `heard CODE BYTES` (nothing was
//! said: `heard - 0`) or `failed - BYTES` with the reason.
use std::collections::{BTreeMap, HashMap};
use std::io::{BufRead, Write};
use tinyasr::{lid, Models, Transcription};

const RATE: usize = 16_000;
/// Up to this long a recording is recognized whole, without the voice detector: it drops lone words.
const WHOLE: usize = 25 * RATE;
/// A phrase shorter than this says too little about its language by its sound.
const SHORT: usize = 5 * RATE;
/// Silence put around a recording recognized whole: a word at its very edge is lost otherwise.
const BEFORE: usize = RATE * 3 / 10;
const AFTER: usize = RATE * 6 / 10;
const BEAM: usize = 4;
/// How much the expected words are favoured. With 3 French begins to repeat itself.
const HINT: f32 = 2.0;
/// Nobody dictates longer: a damaged question must not take all the memory.
const LONGEST: usize = 60 * 60 * RATE;

#[derive(Default)]
struct Question {
    vad: String,
    lid: Option<String>,
    langs: Vec<(String, String)>,
    words: HashMap<String, Vec<String>>,
    names: Vec<String>,
    pcm: Vec<f32>,
}

/// None: the input is closed.
fn question(input: &mut impl BufRead) -> Result<Option<Question>, String> {
    let mut q = Question::default();
    let mut samples = 0;
    let mut line = String::new();
    loop {
        line.clear();
        if input.read_line(&mut line).map_err(|e| e.to_string())? == 0 {
            return Ok(None);
        }
        let l = line.trim_end_matches(['\n', '\r']);
        if l.is_empty() {
            break;
        }
        let (what, rest) = l.split_once(' ').ok_or("a line without a value")?;
        let pair = || rest.split_once(' ').map(|(a, b)| (a.to_string(), b.to_string())).ok_or("a line without a value");
        match what {
            "vad" => q.vad = rest.into(),
            "lid" => q.lid = Some(rest.into()),
            "lang" => q.langs.push(pair()?),
            "word" => {
                let (code, word) = pair()?;
                q.words.entry(code).or_default().push(word);
            }
            "name" => q.names.push(rest.into()),
            "samples" => samples = rest.parse().ok().filter(|n| *n <= LONGEST).ok_or("a wrong number of samples")?,
            _ => {} // of a later version
        }
    }
    let mut raw = vec![0; samples * 4];
    input.read_exact(&mut raw).map_err(|e| e.to_string())?;
    q.pcm = raw.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
    Ok(Some(q))
}

/// What is said, as it is compared with a command: small letters, no marks.
fn plain(text: &str) -> String {
    text.to_lowercase().split(|c: char| !c.is_alphanumeric() && c != '\'').filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

/// Is this Russian? A quarter of the letters is enough: “Открой Google Chrome” is mostly Latin,
/// while English speech read as Russian has a stray word at most.
fn cyrillic(text: &str) -> bool {
    let letters = text.chars().filter(|c| c.is_alphabetic()).count();
    letters > 0 && text.chars().filter(|c| ('\u{0400}'..='\u{04FF}').contains(c)).count() * 4 >= letters
}

/// The language of a phrase and its text. `read` recognizes it as if it were in a language,
/// `sound` tells the language by the sound, when it can.
///
/// How sure the model is does not tell the languages apart: it is as sure of a wrong one. What does:
/// a command every language has a word for, and the letters: read as Russian, English speech
/// still comes out in Latin letters.
fn choose(langs: &[&str], words: &HashMap<String, Vec<String>>, short: bool, mut read: impl FnMut(&str) -> String, sound: impl FnOnce() -> Option<String>) -> (String, String) {
    let mut done: BTreeMap<String, String> = BTreeMap::new();
    let mut text = |l: &str| done.entry(l.to_string()).or_insert_with(|| read(l)).clone();
    let Some(first) = langs.first() else { return Default::default() };
    if langs.len() == 1 {
        return (first.to_string(), text(first));
    }
    if short {
        for l in langs {
            let said = plain(&text(l));
            if !said.is_empty() && words.get(*l).is_some_and(|w| w.iter().any(|w| plain(w) == said)) {
                return (l.to_string(), text(l));
            }
        }
    }
    let by_letters = langs.len() == 2 && langs.contains(&"ru") && langs.contains(&"en");
    let l = if by_letters {
        let russian = text("ru");
        match russian.is_empty() {
            true => first.to_string(),
            false => (if cyrillic(&russian) { "ru" } else { "en" }).to_string(),
        }
    } else {
        Some(()).filter(|_| !short).and_then(|_| sound()).filter(|l| langs.contains(&l.as_str())).unwrap_or_else(|| first.to_string())
    };
    let said = text(&l);
    if !said.is_empty() {
        return (l, said);
    }
    // nothing in that language: perhaps in another
    langs.iter().map(|l| (l.to_string(), text(l))).find(|(_, t)| !t.is_empty()).unwrap_or((l, said))
}

#[derive(Default)]
struct Hearer {
    models: HashMap<String, Models>,
    lid: Option<(String, lid::Model)>,
}

impl Hearer {
    fn answer(&mut self, q: &Question) -> Result<(String, String), String> {
        let threads = std::thread::available_parallelism().map_or(2, |n| n.get().clamp(1, 4));
        // models of languages no longer spoken here go
        self.models.retain(|path, _| q.langs.iter().any(|(_, p)| p == path));
        for (_, path) in &q.langs {
            if !self.models.contains_key(path) {
                let mut m = Models::load_file(path, &q.vad)?;
                m.set_threads(threads);
                self.models.insert(path.clone(), m);
            }
        }
        if let Some(path) = q.lid.as_ref().filter(|p| self.lid.as_ref().is_none_or(|(l, _)| l != *p)) {
            let mut l = lid::Model::from_file(path)?;
            l.set_threads(threads);
            l.set_vad(&std::fs::read(&q.vad).map_err(|e| e.to_string())?)?;
            self.lid = Some((path.clone(), l));
        }
        let langs: Vec<&str> = q.langs.iter().map(|(l, _)| l.as_str()).collect();
        let mut failed = None;
        let read = |l: &str| {
            let path = &q.langs.iter().find(|(c, _)| c == l).expect("one of them").1;
            self.read(&self.models[path], l, q).unwrap_or_else(|e| {
                failed = Some(e);
                String::new()
            })
        };
        let sound = || self.lid.as_ref().and_then(|(_, m)| m.detect(&q.pcm, &langs)).map(|(l, _)| l);
        let heard = choose(&langs, &q.words, q.pcm.len() < SHORT, read, sound);
        match failed {
            Some(e) => Err(e),
            None => Ok(heard),
        }
    }

    fn read(&self, m: &Models, lang: &str, q: &Question) -> Result<String, String> {
        let mut t = Transcription::new(m, lang, BEAM)?;
        let hints: Vec<&str> = q.words.get(lang).into_iter().flatten().chain(&q.names).map(String::as_str).collect();
        if !hints.is_empty() {
            t.set_context_phrases(&hints, HINT);
        }
        if q.pcm.len() <= WHOLE {
            let mut padded = vec![0.0; BEFORE];
            padded.extend_from_slice(&q.pcm);
            padded.resize(padded.len() + AFTER, 0.0);
            return Ok(t.whole(&padded));
        }
        t.push(&q.pcm);
        t.finish();
        let mut text = String::new();
        for w in t.by_ref().flatten() {
            if !w.join && !text.is_empty() {
                text.push(' ');
            }
            text.push_str(&w.text);
        }
        Ok(text)
    }
}

fn main() -> Result<(), String> {
    if std::env::args().any(|a| a == "--licence" || a == "--license") {
        print!("{}", include_str!("../LICENSE"));
        return Ok(());
    }
    let mut input = std::io::BufReader::new(std::io::stdin().lock());
    let mut output = std::io::stdout().lock();
    let mut hearer = Hearer::default();
    while let Some(q) = question(&mut input)? {
        let (what, lang, text) = match hearer.answer(&q) {
            Ok((_, text)) if text.trim().is_empty() => ("heard", "-".to_string(), String::new()),
            Ok((lang, text)) => ("heard", lang, text.trim().to_string()),
            Err(e) => ("failed", "-".to_string(), e),
        };
        write!(output, "{what} {lang} {}\n{text}", text.len()).and_then(|_| output.flush()).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words() -> HashMap<String, Vec<String>> {
        [("ru", vec!["да", "стоп"]), ("en", vec!["yes", "stop", "go on"])].into_iter().map(|(l, w)| (l.to_string(), w.into_iter().map(String::from).collect())).collect()
    }

    /// The language chosen, when the phrase is read so in Russian and so in English.
    fn chosen(langs: &[&str], short: bool, ru: &str, en: &str, sound: Option<&str>) -> (String, String) {
        choose(langs, &words(), short, |l| if l == "ru" { ru.into() } else { en.into() }, || sound.map(String::from))
    }

    #[test]
    fn a_command_tells_its_language() {
        // "yes" read as Russian comes out in Cyrillic
        assert_eq!(chosen(&["ru", "en"], true, "Яс.", "Yes.", None).1, "Yes.");
        assert_eq!(chosen(&["en", "ru"], true, "Да.", "Duh.", None).1, "Да.");
        // both have the word: the language of the person's own
        assert_eq!(chosen(&["ru", "en"], true, "Стоп.", "Stop.", None).0, "ru");
        assert_eq!(chosen(&["en", "ru"], true, "Стоп.", "Stop.", None).0, "en");
    }

    #[test]
    fn the_letters_tell_russian_from_english() {
        assert_eq!(chosen(&["ru", "en"], true, "Open calculator.", "Open Calculator.", None), ("en".into(), "Open Calculator.".into()));
        assert_eq!(chosen(&["en", "ru"], true, "Прокрути вниз.", "Prakruti venise.", None).0, "ru");
        assert_eq!(chosen(&["en", "ru"], false, "Открой YouTube и найди песню.", "Atkroy YouTube.", None).0, "ru");
    }

    #[test]
    fn other_languages_are_told_by_the_sound_of_a_long_phrase_only() {
        assert_eq!(chosen(&["es", "en"], false, "", "text", Some("en")).0, "en");
        assert_eq!(chosen(&["es", "en"], true, "", "text", Some("en")).0, "es");
        assert_eq!(chosen(&["es", "en"], false, "", "text", Some("ru")).0, "es");
        assert_eq!(chosen(&["es", "en"], false, "", "text", None).0, "es");
    }

    #[test]
    fn what_one_language_did_not_hear_another_may() {
        assert_eq!(chosen(&["ru", "en"], true, "", "Open Notes.", None), ("en".into(), "Open Notes.".into()));
        assert_eq!(chosen(&["ru", "en"], true, "", "", None).1, "");
        assert_eq!(chosen(&["ru"], true, "Да.", "", None), ("ru".into(), "Да.".into()));
    }

    #[test]
    fn a_question_is_read_to_its_last_sample() {
        let mut raw = b"vad /v d\nlang ru /m r\nword ru go on\nname Keynote\nlater thing\nsamples 2\n\n".to_vec();
        raw.extend(0.5f32.to_le_bytes());
        raw.extend((-1f32).to_le_bytes());
        raw.extend(b"samples 0\n\n");
        let mut input = &raw[..];
        let q = question(&mut input).unwrap().unwrap();
        assert_eq!((q.vad.as_str(), q.langs[0].1.as_str(), q.words["ru"][0].as_str(), q.names[0].as_str()), ("/v d", "/m r", "go on", "Keynote"));
        assert_eq!(q.pcm, [0.5, -1.0]);
        assert!(question(&mut input).unwrap().unwrap().pcm.is_empty());
        assert!(question(&mut input).unwrap().is_none());
        assert!(question(&mut &b"samples 99999999999\n\n"[..]).is_err());
        assert!(question(&mut &b"samples 4\n\nshort"[..]).is_err());
    }

    #[test]
    fn names_of_programs_do_not_make_a_russian_phrase_english() {
        assert!(cyrillic("Открой YouTube.") && cyrillic("Запусти Visual Studio Code."));
        assert!(!cyrillic("Write to Anna that I will be 15 минут.") && !cyrillic("Open Google Chrome.") && !cyrillic("12 7"));
    }
}
