//! The command `figaro` in any shell of this person, without a password: on macOS a link in
//! `~/.local/bin` to the running program (as the site's `install.sh` makes it), on Windows the
//! program's folder on the person's own PATH. Chats are then told the plain `figaro`, never a
//! path with somebody's home folder in it.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Whether the folder of the command is on the PATH of the person's shell, once looked.
#[cfg_attr(target_os = "windows", allow(dead_code))]
static ON_PATH: OnceLock<bool> = OnceLock::new();

/// The running program itself, through any links.
fn exe() -> Option<PathBuf> {
    std::env::current_exe().ok()?.canonicalize().ok()
}

/// A build in the sources' `target` folder is not the one to put on the PATH.
fn built_here(exe: &Path) -> bool {
    exe.components().any(|c| c.as_os_str() == "target")
}

#[cfg(not(target_os = "windows"))]
fn link() -> Option<PathBuf> {
    Some(dirs::home_dir()?.join(".local/bin/figaro"))
}

/// Ours: a link that leads into a Figaro.app.
#[cfg(not(target_os = "windows"))]
fn ours(to: &Path) -> bool {
    to.ends_with("Figaro.app/Contents/MacOS/figaro")
}

/// Makes the command, if it is not there or one of ours leads elsewhere. Someone else's
/// file of that name is left as it is.
#[cfg(not(target_os = "windows"))]
pub fn install() {
    let (Some(exe), Some(link)) = (exe(), link()) else { return };
    if crate::identity::bundle_path().is_none() || built_here(&exe) {
        return;
    }
    match std::fs::symlink_metadata(&link) {
        Ok(m) if m.file_type().is_symlink() => {
            let Ok(to) = std::fs::read_link(&link) else { return };
            if to == exe || !ours(&to) {
                return;
            }
            if std::fs::remove_file(&link).is_err() {
                return;
            }
        }
        Ok(_) => return,
        Err(_) => {}
    }
    if let Some(dir) = link.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Err(e) = std::os::unix::fs::symlink(&exe, &link) {
        eprintln!("{}: {}", link.display(), e);
    }
}

/// The link is there and leads to this program.
#[cfg(not(target_os = "windows"))]
fn installed() -> bool {
    let (Some(exe), Some(link)) = (exe(), link()) else { return false };
    link.canonicalize().is_ok_and(|to| to == exe)
}

/// The PATH of the person's own shell: the window's is not it. Asked of the login shell once.
#[cfg(not(target_os = "windows"))]
fn shell_path() -> String {
    use std::io::Read;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".into());
    let Ok(mut child) = Command::new(shell).args(["-ilc", "printf '\\n__PATH=%s\\n' \"$PATH\""]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn() else {
        return String::new();
    };
    let from = Instant::now();
    while from.elapsed() < Duration::from_secs(5) {
        if let Ok(Some(_)) = child.try_wait() {
            let mut out = String::new();
            let _ = child.stdout.take().map(|mut o| o.read_to_string(&mut out));
            return out.lines().find_map(|l| l.strip_prefix("__PATH=")).unwrap_or_default().to_string();
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let _ = child.kill();
    String::new()
}

#[cfg(not(target_os = "windows"))]
fn has(path: &str, dir: &Path) -> bool {
    std::env::split_paths(path).any(|p| p == dir)
}

/// Looks at the shell's PATH, once; slow, so not on the window's thread.
#[cfg(not(target_os = "windows"))]
pub fn look() {
    let Some(dir) = link().and_then(|l| l.parent().map(Path::to_path_buf)) else { return };
    let _ = ON_PATH.set(has(&shell_path(), &dir));
}

/// How a shell of this person calls the program; None: by its whole path.
#[cfg(not(target_os = "windows"))]
pub fn name() -> Option<&'static str> {
    if !installed() {
        return None;
    }
    let dir = link()?.parent()?.to_path_buf();
    // a command run in a terminal has the shell's own PATH
    let here = std::env::var("PATH").is_ok_and(|p| has(&p, &dir));
    Some(spoken(true, here || ON_PATH.get() == Some(&true)))
}

/// What to tell a chat when the link is there: the bare name if the shell finds it, else the
/// link by `~`, which is the same on every computer.
#[cfg_attr(target_os = "windows", allow(dead_code))]
fn spoken(linked: bool, on_path: bool) -> &'static str {
    match (linked, on_path) {
        (_, true) => "figaro",
        _ => "~/.local/bin/figaro",
    }
}

#[cfg(target_os = "windows")]
fn same(a: &str, b: &Path) -> bool {
    a.trim().trim_end_matches('\\').eq_ignore_ascii_case(b.to_string_lossy().trim_end_matches('\\'))
}

/// Puts the program's folder on the person's own PATH, if it is not there, and tells the
/// programs started from now on.
#[cfg(target_os = "windows")]
pub fn install() {
    use windows_sys::Win32::System::Registry::{RegCloseKey, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_EXPAND_SZ, REG_SZ};
    use windows_sys::Win32::UI::WindowsAndMessaging::{SendMessageTimeoutW, HWND_BROADCAST, SMTO_ABORTIFHUNG, WM_SETTINGCHANGE};
    let Some(dir) = exe().and_then(|e| e.parent().map(Path::to_path_buf)) else { return };
    if built_here(&dir) {
        return;
    }
    // canonicalize gives \\?\C:\…, which a PATH does not use
    let dir = PathBuf::from(dir.to_string_lossy().trim_start_matches(r"\\?\"));
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let (key_name, value) = (wide("Environment"), wide("Path"));
    unsafe {
        let mut key: HKEY = std::ptr::null_mut();
        if RegOpenKeyExW(HKEY_CURRENT_USER, key_name.as_ptr(), 0, KEY_READ | KEY_WRITE, &mut key) != 0 {
            return;
        }
        let (mut kind, mut size) = (0u32, 0u32);
        let had = RegQueryValueExW(key, value.as_ptr(), std::ptr::null(), &mut kind, std::ptr::null_mut(), &mut size) == 0;
        let mut now = String::new();
        if had && size > 0 {
            let mut buf = vec![0u16; size as usize / 2 + 1];
            if RegQueryValueExW(key, value.as_ptr(), std::ptr::null(), &mut kind, buf.as_mut_ptr() as *mut u8, &mut size) == 0 {
                now = String::from_utf16_lossy(&buf[..size as usize / 2]).trim_end_matches('\0').to_string();
            }
        }
        if now.split(';').any(|p| same(p, &dir)) {
            RegCloseKey(key);
            return;
        }
        let new = if now.trim().is_empty() { dir.display().to_string() } else { format!("{};{}", now.trim_end_matches(';'), dir.display()) };
        let data = wide(&new);
        let kind = if had && kind == REG_SZ { REG_SZ } else { REG_EXPAND_SZ };
        let set = RegSetValueExW(key, value.as_ptr(), 0, kind, data.as_ptr() as *const u8, (data.len() * 2) as u32);
        RegCloseKey(key);
        if set == 0 {
            let env = wide("Environment");
            SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, 0, env.as_ptr() as isize, SMTO_ABORTIFHUNG, 2000, std::ptr::null_mut());
        }
    }
}

#[cfg(target_os = "windows")]
pub fn look() {}

/// The program's folder was on the PATH this program was started with: a shell started now
/// finds `figaro` too.
#[cfg(target_os = "windows")]
pub fn name() -> Option<&'static str> {
    let dir = exe()?.parent()?.to_path_buf();
    let dir = PathBuf::from(dir.to_string_lossy().trim_start_matches(r"\\?\"));
    std::env::var("PATH").ok()?.split(';').any(|p| same(p, &dir)).then_some("figaro")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chat_is_told_no_home_folder_once_the_command_is_there() {
        for on_path in [true, false] {
            let cmd = spoken(true, on_path);
            let said = crate::chat::message(cmd, "~/Applications/Figaro.app/Contents/MacOS/figaro");
            assert!(!said.contains("/Users/") && !said.contains("/home/") && !said.contains(r"\Users\"), "{said}");
            assert!(said.contains(&format!("{cmd} engine guide")) && said.contains(&format!("{cmd} pilot --task")), "{said}");
            assert_eq!(said.contains("~/Applications"), cmd == "figaro", "{said}");
        }
        assert_eq!(spoken(true, true), "figaro");
    }

    #[test]
    fn a_build_in_the_sources_is_not_put_on_the_path() {
        assert!(built_here(Path::new("/x/app/target/release/figaro")));
        assert!(!built_here(Path::new("/Applications/Figaro.app/Contents/MacOS/figaro")));
    }
}
