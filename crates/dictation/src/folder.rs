//! The folder with the settings and the models.
use std::path::PathBuf;

static DATA_DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// The own folder of the program the dictation lives in. Set once, before the first read.
pub fn set_data_dir(dir: PathBuf) {
    let _ = DATA_DIR.set(dir);
}

/// The folder with the settings and the models; unless the program says otherwise, the
/// one Figaro gives it.
pub fn data_dir() -> PathBuf {
    if let Some(dir) = DATA_DIR.get() {
        return dir.clone();
    }
    let (home, under) = if cfg!(windows) { ("APPDATA", "figaro") } else { ("HOME", "Library/Application Support/figaro/dictation") };
    std::env::var_os(home).map(PathBuf::from).unwrap_or_else(|| PathBuf::from(".")).join(under)
}
