//! The libraries inside the program, with their notices and licences: they ask to go along
//! with every copy. `scripts/licences.py` writes the list.

use std::path::PathBuf;

pub const TEXT: &str = include_str!("../THIRD_PARTY.txt");

/// `figaro licences`.
pub fn print() -> i32 {
    use std::io::Write;
    // a reader that stops early, like `head`, is no failure
    let _ = std::io::stdout().write_all(TEXT.as_bytes());
    0
}

/// The list as a file, to be opened in the person's own text program.
pub fn file() -> std::io::Result<PathBuf> {
    let dir = crate::datadir::dir();
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("licences.txt");
    std::fs::write(&path, TEXT)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::TEXT;

    #[test]
    fn the_list_has_what_the_licences_ask_for() {
        for part in ["Mozilla Public License", "SIL OPEN FONT LICENSE", "The ggml authors", "CPUI\nCopyright"] {
            assert!(TEXT.contains(part), "{part}");
        }
        // nothing inside is under the GPL
        assert!(!TEXT.contains("                    GNU GENERAL PUBLIC LICENSE"));
        assert!(!TEXT.contains("/Users/"));
    }
}
