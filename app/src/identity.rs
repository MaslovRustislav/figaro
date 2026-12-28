//! Whose permissions does macOS check? TCC asks the *responsible* process: for a
//! program started by Finder or `open` that is the program itself, but for a
//! program started by another app (a terminal, an IDE, an agent) it is
//! that parent app. Then the toggle for Figaro in System Settings is on and
//! clicks still fail. To avoid that, the program re-starts itself as its own
//! responsible process (the same thing Terminal does for its shells) and waits
//! for that copy, so the starter still sees one running program.

use std::path::{Path, PathBuf};

/// The bundle identifier, the same as in bundle.sh. macOS ties the permissions to it, and an
/// update has to have it too: changed after a release, the installed copies refuse the next one.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub const BUNDLE: &str = "app.figaro";

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub const CHILD_ENV: &str = "FIGARO_SELF_RESPONSIBLE";

/// The .app the program runs from, if any.
pub fn bundle_path() -> Option<PathBuf> {
    // called through a link, as `figaro` in ~/.local/bin is
    let exe = std::env::current_exe().ok()?.canonicalize().ok()?;
    exe.ancestors().find(|p| p.extension().map(|e| e == "app").unwrap_or(false)).map(|p| p.to_path_buf())
}

/// The .app that permissions should belong to: the running bundle, or the one
/// `bundle.sh` built next to the sources.
pub fn app_bundle() -> Option<PathBuf> {
    bundle_path().or_else(|| {
        let built = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/dist/Figaro.app"));
        built.exists().then_some(built)
    })
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn bundle_exe(app: &Path) -> PathBuf {
    app.join("Contents/MacOS/figaro")
}

/// If started by another app, run the bundle's executable as its own
/// responsible process with the same arguments, wait for it and return its exit
/// code. Returns None when no re-start is needed or possible.
#[cfg(target_os = "macos")]
pub fn become_responsible(args: &[String]) -> Option<i32> {
    use std::ffi::CString;
    if std::env::var_os(CHILD_ENV).is_some() || std::env::var_os("FIGARO_NO_RESPAWN").is_some() {
        return None;
    }
    // Started by launchd (Finder, Dock, `open`): already responsible for itself.
    if unsafe { libc::getppid() } == 1 {
        return None;
    }
    let exe = app_bundle().map(|a| bundle_exe(&a)).filter(|p| p.exists()).or_else(|| std::env::current_exe().ok())?;

    type Disclaim = unsafe extern "C" fn(*mut libc::posix_spawnattr_t, libc::c_int) -> libc::c_int;
    let sym = unsafe { libc::dlsym(libc::RTLD_DEFAULT, c"responsibility_spawnattrs_setdisclaim".as_ptr()) };
    if sym.is_null() {
        return None;
    }
    let disclaim: Disclaim = unsafe { std::mem::transmute(sym) };

    let path = CString::new(exe.to_string_lossy().as_bytes()).ok()?;
    let mut argv_owned: Vec<CString> = vec![path.clone()];
    argv_owned.extend(args.iter().skip(1).filter_map(|a| CString::new(a.as_bytes()).ok()));
    let mut argv: Vec<*mut libc::c_char> = argv_owned.iter().map(|c| c.as_ptr() as *mut _).collect();
    argv.push(std::ptr::null_mut());
    let mut env_owned: Vec<CString> =
        std::env::vars_os().filter_map(|(k, v)| CString::new(format!("{}={}", k.to_string_lossy(), v.to_string_lossy())).ok()).collect();
    env_owned.push(CString::new(format!("{}=1", CHILD_ENV)).ok()?);
    let mut envp: Vec<*mut libc::c_char> = env_owned.iter().map(|c| c.as_ptr() as *mut _).collect();
    envp.push(std::ptr::null_mut());

    unsafe {
        let mut attr: libc::posix_spawnattr_t = std::ptr::null_mut();
        if libc::posix_spawnattr_init(&mut attr) != 0 {
            return None;
        }
        disclaim(&mut attr, 1);
        let mut pid: libc::pid_t = 0;
        let rc = libc::posix_spawn(&mut pid, path.as_ptr(), std::ptr::null(), &attr, argv.as_ptr(), envp.as_ptr());
        libc::posix_spawnattr_destroy(&mut attr);
        if rc != 0 {
            return None;
        }
        let mut status: libc::c_int = 0;
        while libc::waitpid(pid, &mut status, 0) < 0 {
            if std::io::Error::last_os_error().raw_os_error() != Some(libc::EINTR) {
                return Some(1);
            }
        }
        Some(if libc::WIFEXITED(status) { libc::WEXITSTATUS(status) } else { 1 })
    }
}

#[cfg(not(target_os = "macos"))]
pub fn become_responsible(_args: &[String]) -> Option<i32> {
    None
}

/// The command that has macOS start Figaro's app at `exe` with `args`, when this process was
/// started by another program (a terminal, a coding agent). A process it starts itself is
/// counted with that program even when it answers for its own permissions: at the first look
/// at the screen macOS asks the person to let *that* program record it. None when Figaro
/// answers for itself already, or there is no app to open.
#[cfg(target_os = "macos")]
pub fn opened_by_system(exe: &Path, args: &[&str], log: &Path) -> Option<std::process::Command> {
    let app = exe.ancestors().find(|p| p.extension().is_some_and(|e| e == "app"))?;
    if answers_for_us(exe) {
        return None;
    }
    let mut c = std::process::Command::new("/usr/bin/open");
    c.args(["-g", "-n"]).arg("--stderr").arg(log);
    // by name alone: a value (a key among them) would be seen in the list of processes
    for (k, _) in std::env::vars().filter(|(k, _)| k.starts_with("FIGARO_") && k != CHILD_ENV) {
        c.arg("--env").arg(k);
    }
    c.arg("-a").arg(app).arg("--args").args(args);
    c.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    Some(c)
}

/// Whether the process macOS holds responsible for this one is Figaro's app at `exe`.
#[cfg(target_os = "macos")]
fn answers_for_us(exe: &Path) -> bool {
    type Responsible = unsafe extern "C" fn(libc::pid_t) -> libc::pid_t;
    // SAFETY: looked up by name and checked for null; it takes and returns a pid.
    let sym = unsafe { libc::dlsym(libc::RTLD_DEFAULT, c"responsibility_get_pid_responsible_for_pid".as_ptr()) };
    if sym.is_null() {
        return true;
    }
    let of: Responsible = unsafe { std::mem::transmute(sym) };
    let mut path = vec![0u8; 4096];
    let n = unsafe { libc::proc_pidpath(of(libc::getpid()), path.as_mut_ptr().cast(), path.len() as u32) };
    n > 0 && Path::new(&*String::from_utf8_lossy(&path[..n as usize])) == exe
}

/// Start a fresh copy of the program (after Screen Recording was granted macOS
/// only applies it to a new process) and quit this one.
#[cfg(target_os = "macos")]
pub fn relaunch() -> ! {
    if let Some(app) = app_bundle() {
        let _ = std::process::Command::new("/usr/bin/open").arg("-n").arg(&app).spawn();
    } else if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe).spawn();
    }
    // _exit: skip C++ static destructors (whisper.cpp's Metal device asserts in them).
    crate::ipc::exit_now(0)
}

/// Which process macOS holds responsible for this one (its permissions apply).
#[cfg(target_os = "macos")]
pub fn responsible_pid() -> Option<i32> {
    type Get = unsafe extern "C" fn(libc::pid_t) -> libc::pid_t;
    let sym = unsafe { libc::dlsym(libc::RTLD_DEFAULT, c"responsibility_get_pid_responsible_for_pid".as_ptr()) };
    if sym.is_null() {
        return None;
    }
    let f: Get = unsafe { std::mem::transmute(sym) };
    Some(unsafe { f(libc::getpid()) })
}

#[cfg(not(target_os = "macos"))]
pub fn responsible_pid() -> Option<i32> {
    None
}
