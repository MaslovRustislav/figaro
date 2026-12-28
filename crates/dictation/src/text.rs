//! What happens to the words between recognition and insertion.
use unicode_segmentation::UnicodeSegmentation;

/// Removes the sound marks (`[BLANK_AUDIO]`, `(music)`, `*sigh*`, `♪`) that Whisper writes where nobody
/// spoke. Taken from the dictation of a neighboring project of the author.
pub fn speech_only(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while at < chars.len() {
        let c = chars[at];
        let close = match c {
            '[' => ']',
            '(' => ')',
            '*' => '*',
            '♪' | '♫' => c,
            _ => {
                out.push(c);
                at += 1;
                continue;
            }
        };
        match chars[at + 1..].iter().position(|x| *x == close) {
            Some(n) if c != '*' || n > 0 => {
                out.push(' ');
                at += n + 2;
            }
            _ if matches!(c, '♪' | '♫') => {
                out.push(' ');
                at += 1;
            }
            _ => {
                out.push(c);
                at += 1;
            }
        }
    }
    let mut spaced = out.split_whitespace().collect::<Vec<_>>().join(" ");
    for punct in [" ,", " .", " ?", " !", " ;", " :"] {
        spaced = spaced.replace(punct, &punct[1..]);
    }
    spaced
}

/// In silence and noise Whisper sometimes "hears" captions from the videos it was trained on:
/// the whole of a caption under `dictation.invention`, or its start under `dictation.invention_start`.
pub fn is_whisper_invention(text: &str) -> bool {
    let t = text.to_lowercase();
    let t = t.trim().trim_end_matches(['.', '!', '…']);
    lang::words("dictation.invention_start").iter().any(|start| t.starts_with(start)) || lang::words("dictation.invention").contains(&t)
}

/// The words two recognitions in a row agree on, without the last: it may still change.
pub fn stable_words(before: &str, now: &str) -> String {
    let agreed = before.split_whitespace().zip(now.split_whitespace()).take_while(|(a, b)| a == b).count();
    now.split_whitespace().take(agreed.saturating_sub(1)).collect::<Vec<_>>().join(" ")
}

/// How many times to press Delete to remove the typed text. The key erases a whole visible character
/// (a letter with its accent, a compound emoji), not one code point at a time.
pub fn backspaces(text: &str) -> usize {
    text.graphemes(true).count()
}

/// The text without its last `count` visible characters.
pub fn without_last(text: &str, count: usize) -> &str {
    if count == 0 {
        return text;
    }
    let end = text.grapheme_indices(true).rev().nth(count - 1).map_or(0, |(at, _)| at);
    &text[..end]
}

/// How to turn what is already typed into the final text: how many characters to erase and what to add.
/// The common beginning is counted in whole visible characters.
pub fn correction(typed: &str, ready: &str) -> (usize, String) {
    let same: usize = typed.graphemes(true).zip(ready.graphemes(true)).take_while(|(a, b)| a == b).map(|(a, _)| a.len()).sum();
    (backspaces(&typed[same..]), ready[same..].to_string())
}

/// Whether a space is needed between the character already there and the new text.
pub fn needs_leading_space(previous: char, text: &str) -> bool {
    let Some(first) = text.chars().next() else { return false };
    if previous.is_whitespace() || "([{«“‘„/-".contains(previous) {
        return false;
    }
    if first.is_whitespace() || ".,;:!?)]}»”…%".contains(first) {
        return false;
    }
    true
}

/// The text to insert after `previous`, what stands before the caret (if that is known).
pub fn continuing(text: &str, previous: Option<char>) -> String {
    let text = text.trim();
    match previous {
        Some(p) if needs_leading_space(p, text) => format!(" {text}"),
        _ => text.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sound_marks_are_removed() {
        assert_eq!(speech_only("[BLANK_AUDIO]"), "");
        assert_eq!(speech_only("Привет (музыка) , мир"), "Привет, мир");
    }

    #[test]
    fn spaces_between_phrases() {
        assert_eq!(continuing("Дальше", Some('.')), " Дальше");
        assert_eq!(continuing("слово", Some('«')), "слово");
        assert_eq!(continuing(", и ещё", Some('а')), ", и ещё");
        assert_eq!(continuing("Привет", None), "Привет");
    }

    #[test]
    fn live_words_and_corrections() {
        assert_eq!(stable_words("привет как дела", "привет как дела у тебя"), "привет как");
        assert_eq!(stable_words("привет", "пока"), "");
        assert_eq!(correction("Привет как", "Привет, как дела"), (4, ", как дела".to_string()));
    }

    #[test]
    fn accents_and_emoji_are_erased_whole() {
        // "é" made of two code points is erased by one press and does not touch the space before it.
        assert_eq!(correction("a e\u{301}", "a x"), (1, "x".to_string()));
        // The accent appeared later: the letter is typed again together with it.
        assert_eq!(correction("ab", "ab\u{301}"), (1, "b\u{301}".to_string()));
        let family = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}";
        assert_eq!(correction(&format!("мы {family}"), "мы "), (1, String::new()));
        assert_eq!(backspaces(family), 1);
        assert_eq!(without_last(&format!("мы {family}"), 1), "мы ");
        assert_eq!(without_last("да", 0), "да");
        assert_eq!(without_last("да", 5), "");
    }

    #[test]
    fn inventions() {
        assert!(is_whisper_invention("Продолжение следует..."));
        assert!(is_whisper_invention("Thanks for watching!"));
        assert!(!is_whisper_invention("Продолжение следует в пятницу, не забудь."));
    }
}
