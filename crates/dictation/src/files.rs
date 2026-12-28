//! Writing files without damaging the earlier ones, and temporary files that must not stay on disk.
use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// A name that neither this process nor, most likely, the disk has had yet.
fn unique(prefix: &str, suffix: &str) -> String {
    static NUMBER: AtomicU64 = AtomicU64::new(0);
    let number = NUMBER.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0);
    format!("{prefix}-{}-{number}-{nanos}{suffix}", std::process::id())
}

/// Creates a new file. An existing file or a link with the same name is not opened.
fn create_new(folder: &Path, prefix: &str, suffix: &str, mode: u32) -> io::Result<(PathBuf, File)> {
    let path = folder.join(unique(prefix, suffix));
    let file = OpenOptions::new().write(true).create_new(true).mode(mode).open(&path)?;
    Ok((path, file))
}

/// Replaces the whole file: the new contents are first fully written beside it and only then get the
/// name. If something fails, the old file stays as it was, and a reader never sees half of it.
pub fn write_atomically(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let folder = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let (part, mut file) = create_new(folder, &format!(".{name}"), ".part", 0o666)?;
    let written = file.write_all(bytes).and_then(|()| file.sync_all()).and_then(|()| std::fs::rename(&part, path));
    if written.is_err() {
        // The original error matters more: an unfinished file beside it does no harm.
        let _ = std::fs::remove_file(&part);
    }
    written
}

/// A temporary file only its own user can access. It is deleted when it is dropped, also after a
/// write error: it may hold sound from the microphone.
pub struct PrivateFile {
    path: PathBuf,
    file: File,
}

impl PrivateFile {
    pub fn create(folder: &Path, prefix: &str, suffix: &str) -> io::Result<PrivateFile> {
        let (path, file) = create_new(folder, prefix, suffix, 0o600)?;
        Ok(PrivateFile { path, file })
    }

    pub fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.file.write_all(bytes)?;
        self.file.flush()
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for PrivateFile {
    fn drop(&mut self) {
        match std::fs::remove_file(&self.path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => {
                // Could not delete it: at least do not leave the contents in the file.
                let emptied = self.file.set_len(0);
                eprintln!("temporary file {} was not deleted: {e}; emptied: {}", self.path.display(), emptied.is_ok());
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn folder(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(unique(name, ""));
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn replacing_leaves_no_leftovers() {
        let dir = folder("figaro-files");
        let file = dir.join("a.json");
        write_atomically(&file, b"one").unwrap();
        write_atomically(&file, b"two").unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"two");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn private_file_is_private_and_disappears() {
        let dir = folder("figaro-private");
        let mut file = PrivateFile::create(&dir, "speech", ".wav").unwrap();
        file.write(b"sound").unwrap();
        let path = file.path().to_path_buf();
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o077, 0);
        drop(file);
        assert!(!path.exists());
        let _ = std::fs::remove_dir_all(dir);
    }
}
