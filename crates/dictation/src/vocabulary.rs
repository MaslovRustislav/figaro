//! Words and names the person asks to recognize, and the prompt for Whisper.

/// No more words than this, and no more characters in a word, are taken: Whisper's prompt is short.
const MOST_WORDS: usize = 60;
const MOST_LETTERS: usize = 60;
/// The model does not read the whole of a Whisper prompt longer than this.
const MOST_PROMPT: usize = 600;

/// Words from the setting: separated by commas, semicolons or new lines, without repeats.
pub fn words(text: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for word in text.split([',', ';', '\n']).map(str::trim).filter(|w| !w.is_empty()) {
        let word: String = word.chars().take(MOST_LETTERS).collect();
        if !found.iter().any(|known| known.to_lowercase() == word.to_lowercase()) {
            found.push(word);
        }
    }
    found.truncate(MOST_WORDS);
    found
}

/// A sample of dictated text and the words before the vocabulary, per language code
/// (`prompts.json`; Whisper knows more languages than the interface has).
#[derive(serde::Deserialize)]
struct Style {
    sample: String,
    names: String,
}

fn styles() -> &'static std::collections::BTreeMap<String, Style> {
    static STYLES: std::sync::OnceLock<std::collections::BTreeMap<String, Style>> = std::sync::OnceLock::new();
    STYLES.get_or_init(|| serde_json::from_str(include_str!("../prompts.json")).expect("prompts.json"))
}

/// The prompt for Whisper: a sample of how the text should look (punctuation, capitals) and the words from the vocabulary.
/// The model continues the text in the same spirit, so with a prompt in Russian it puts commas and full stops.
pub fn prompt(language: &str, vocabulary: &[String]) -> String {
    let style = styles().get(language);
    let sample = style.map_or("", |s| s.sample.as_str());
    let list = if vocabulary.is_empty() {
        String::new()
    } else {
        let label = style.map_or("Names and terms", |s| s.names.as_str());
        format!(" {label}: {}.", vocabulary.join(", "))
    };
    let text = format!("{sample}{list}");
    text.trim().chars().take(MOST_PROMPT).collect()
}

/// The prompt must not end up in the result: on a quiet recording Whisper sometimes repeats it.
pub fn echoes(text: &str, prompt: &str) -> bool {
    let (t, p) = (text.trim().to_lowercase(), prompt.to_lowercase());
    (t.chars().count() >= 12 && p.contains(&t)) || styles().values().any(|style| made_of(&t, &style.sample))
}

/// From noise Whisper makes the sample over and over, with an "and" in between.
fn made_of(text: &str, style: &str) -> bool {
    let split = |s: &str| s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect::<Vec<_>>();
    let (said, sample) = (split(text), split(style));
    said.len() >= 5 && said.iter().filter(|w| sample.contains(w)).count() * 10 >= said.len() * 9
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_are_split_cleaned_and_deduplicated() {
        assert_eq!(words(" Вася, Петя;\nвася ,, Ольга Ивановна "), ["Вася", "Петя", "Ольга Ивановна"]);
        assert!(words("  ,\n").is_empty());
    }

    #[test]
    fn the_russian_prompt_teaches_punctuation_and_lists_the_words() {
        let text = prompt("ru", &["Васильев".to_string(), "Figaro".to_string()]);
        assert!(text.contains("пунктуацией") && text.ends_with("Васильев, Figaro."));
        assert_eq!(prompt("de", &[]), "");
    }

    #[test]
    fn a_prompt_is_never_longer_than_the_limit() {
        let many: Vec<String> = (0..60).map(|i| format!("слово{i}")).collect();
        assert!(prompt("ru", &many).chars().count() <= MOST_PROMPT);
    }

    #[test]
    fn an_echoed_prompt_is_recognised_but_real_speech_is_not() {
        let p = prompt("ru", &[]);
        assert!(echoes("Это запись диктовки на русском языке.", &p));
        assert!(!echoes("Позвоните Анне завтра", &p));
        assert!(!echoes("да", &p));
        // made of noise, in another language than the prompt
        assert!(echoes("The text has proper punctuation and the text has proper punctuation.", &p));
        assert!(!echoes("Исправь пунктуацию в этом тексте и сохрани файл", &p));
    }
}
