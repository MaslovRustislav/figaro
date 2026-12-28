//! The one folder where the program keeps everything: settings, the server's token,
//! speech models, logs and sockets.

use std::io::Write;
use std::path::{Path, PathBuf};

const NAME: &str = "figaro";

pub fn dir() -> PathBuf {
    dirs::data_dir().unwrap_or_else(std::env::temp_dir).join(NAME)
}

/// Writes `bytes` to `path` whole or not at all: into a file beside it, then renamed
/// over it, so a crash or a full disk never leaves half a settings file. With `secret`
/// only the owner may read it (on Unix), from before the first byte goes in.
pub fn write_whole(path: &Path, bytes: &[u8], secret: bool) -> std::io::Result<()> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);
    let name = path.file_name().ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "no file name"))?;
    let tmp = path.with_file_name(format!(".{}.{}-{}.tmp", name.to_string_lossy(), std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    let written = (|| {
        let mut o = std::fs::OpenOptions::new();
        o.write(true).create_new(true);
        #[cfg(unix)]
        if secret {
            use std::os::unix::fs::OpenOptionsExt;
            o.mode(0o600);
        }
        #[cfg(not(unix))]
        let _ = secret;
        let mut f = o.open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp, path)
    })();
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    written
}

/// A log or journal past `most` bytes keeps only its newest half, from a whole line on.
pub fn trim_log(path: &Path, most: u64) {
    if std::fs::metadata(path).map(|m| m.len()).unwrap_or(0) <= most {
        return;
    }
    let Ok(all) = std::fs::read(path) else { return };
    let from = all.len().saturating_sub((most / 2) as usize);
    let from = all[from..].iter().position(|b| *b == b'\n').map_or(all.len(), |i| from + i + 1);
    let _ = write_whole(path, &all[from..], false);
}

/// Keeps the `keep` newest files of `dir` and deletes the rest.
pub fn keep_newest(dir: &Path, keep: usize) {
    let Ok(list) = std::fs::read_dir(dir) else { return };
    let mut files: Vec<(std::time::SystemTime, PathBuf)> = list
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .map(|e| (e.metadata().and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH), e.path()))
        .collect();
    if files.len() <= keep {
        return;
    }
    files.sort();
    for (_, p) in &files[..files.len() - keep] {
        let _ = std::fs::remove_file(p);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("figaro-{}-{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_file_is_written_whole_over_the_old_one() {
        let d = scratch("whole");
        let p = d.join("brain.json");
        write_whole(&p, b"old", false).unwrap();
        write_whole(&p, b"{\"token\":\"x\"}", true).unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "{\"token\":\"x\"}");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&p).unwrap().permissions().mode() & 0o777, 0o600);
        }
        // nothing is left beside it
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1);
        // a folder that is not there: an error, and the old file is as it was
        assert!(write_whole(&d.join("no/such.json"), b"x", false).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_long_log_keeps_its_newest_whole_lines() {
        let d = scratch("trim");
        let p = d.join("serve.log");
        let text: String = (0..1000).map(|i| format!("line {}\n", i)).collect();
        std::fs::write(&p, &text).unwrap();
        trim_log(&p, 100_000);
        assert_eq!(std::fs::read_to_string(&p).unwrap(), text, "a short log stays");
        trim_log(&p, 1000);
        let left = std::fs::read_to_string(&p).unwrap();
        assert!(left.len() <= 500 && left.len() > 400, "{}", left.len());
        assert!(left.starts_with("line ") && left.ends_with("line 999\n"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn only_the_newest_pictures_stay() {
        let d = scratch("frames");
        for i in 0..30 {
            let p = d.join(format!("observe-f{}.png", i));
            std::fs::write(&p, "x").unwrap();
            let at = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000 + i);
            std::fs::File::options().write(true).open(&p).unwrap().set_modified(at).unwrap();
        }
        keep_newest(&d, 20);
        let mut left: Vec<u64> = std::fs::read_dir(&d).unwrap().flatten().map(|e| e.file_name().to_string_lossy().trim_start_matches("observe-f").trim_end_matches(".png").parse().unwrap()).collect();
        left.sort();
        assert_eq!(left, (10..30).collect::<Vec<_>>());
        let _ = std::fs::remove_dir_all(&d);
    }
}
