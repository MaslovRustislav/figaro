//! Local sockets for the engine and the ear: Unix domain sockets on macOS, and
//! the same AF_UNIX sockets on Windows 10+ (through `uds_windows`). A socket file
//! lives in the per-user support folder.

#[cfg(unix)]
pub use std::os::unix::net::{UnixListener, UnixStream};
#[cfg(windows)]
pub use uds_windows::{UnixListener, UnixStream};

/// Only this user may talk to the socket: it moves the mouse and types.
/// On Windows the file inherits the ACL of the user's own AppData folder.
pub fn owner_only(path: &std::path::Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    #[cfg(not(unix))]
    let _ = path;
}

/// End the process at once, without C++ static destructors (whisper.cpp's Metal
/// device asserts in them on macOS).
pub fn exit_now(code: i32) -> ! {
    #[cfg(unix)]
    unsafe {
        libc::_exit(code)
    }
    #[cfg(not(unix))]
    std::process::exit(code)
}

/// End another process of this user at once (an engine that stopped answering).
pub fn kill(pid: u32) {
    if pid == 0 || pid == std::process::id() {
        return;
    }
    #[cfg(unix)]
    unsafe {
        libc::kill(pid as i32, libc::SIGKILL);
    }
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Threading::{OpenProcess, TerminateProcess, PROCESS_TERMINATE};
        let h = OpenProcess(PROCESS_TERMINATE, 0, pid);
        if !h.is_null() {
            TerminateProcess(h, 1);
            CloseHandle(h);
        }
    }
}

/// Whether `pid` is a running copy of this program: a number left in a pid file may
/// belong to another program by now, which must not be ended.
pub fn is_figaro(pid: u32) -> bool {
    let name = |p: &std::path::Path| p.file_name().map(|n| n.to_string_lossy().to_lowercase());
    match (std::env::current_exe().ok().and_then(|e| name(&e)), exe_path(pid).and_then(|e| name(&e))) {
        (Some(ours), Some(theirs)) => ours == theirs,
        _ => false,
    }
}

#[cfg(target_os = "macos")]
fn exe_path(pid: u32) -> Option<std::path::PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    let mut buf = vec![0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    // SAFETY: the buffer is as long as the size passed with it.
    let n = unsafe { libc::proc_pidpath(pid as i32, buf.as_mut_ptr().cast(), buf.len() as u32) };
    (n > 0).then(|| std::ffi::OsStr::from_bytes(&buf[..n as usize]).into())
}

#[cfg(windows)]
fn exe_path(pid: u32) -> Option<std::path::PathBuf> {
    crate::desktop::process_exe(pid).map(Into::into)
}

#[cfg(not(any(target_os = "macos", windows)))]
fn exe_path(pid: u32) -> Option<std::path::PathBuf> {
    std::fs::read_link(format!("/proc/{}/exe", pid)).ok()
}

/// Detach a background child from the caller: closing the terminal or Ctrl-C there
/// does not stop it, and on Windows it gets no console window.
pub fn detach(cmd: &mut std::process::Command) {
    #[cfg(unix)]
    unsafe {
        use std::os::unix::process::CommandExt;
        cmd.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        cmd.creation_flags(CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW);
        keep_own_output();
    }
}

/// A child on Windows gets every handle that may be inherited, whatever its own output is:
/// it would hold the caller's pipe open for as long as it lives, and an agent that reads
/// our answer to its end would wait for the engine to exit.
#[cfg(windows)]
fn keep_own_output() {
    use windows_sys::Win32::Foundation::{SetHandleInformation, HANDLE_FLAG_INHERIT};
    use windows_sys::Win32::System::Console::{GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE};
    for which in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
        unsafe { SetHandleInformation(GetStdHandle(which), HANDLE_FLAG_INHERIT, 0) };
    }
}

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// A console program started from a windowless process would open a console window:
/// this one starts without it.
#[cfg(windows)]
pub fn no_console(cmd: &mut std::process::Command) -> &mut std::process::Command {
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(CREATE_NO_WINDOW)
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_a_copy_of_this_program_counts() {
        assert!(super::is_figaro(std::process::id()));
        // launchd, or no process at all elsewhere
        assert!(!super::is_figaro(1));
        assert!(!super::is_figaro(u32::MAX));
    }
}
