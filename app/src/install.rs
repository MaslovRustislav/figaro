//! A Figaro opened where a download lands (Downloads, the Desktop, a disk image, or the
//! hidden folder macOS runs such apps from) offers to move itself to Applications, as
//! dragging it there would: permissions and updates then stay with one copy.

#[cfg(target_os = "macos")]
use std::path::{Path, PathBuf};

/// Not in Applications but where things are downloaded or opened from once.
#[cfg(target_os = "macos")]
fn outside(app: &Path) -> bool {
    let p = app.display().to_string();
    if p.starts_with("/Applications/") || p.contains("/Applications/") {
        return false;
    }
    ["/AppTranslocation/", "/Downloads/", "/Desktop/", "/Volumes/", "/private/var/folders/", "/tmp/"].iter().any(|w| p.contains(w))
}

/// Ask once at the start of the window; on yes, move and start from Applications.
#[cfg(target_os = "macos")]
pub fn offer() {
    let Some(app) = crate::identity::bundle_path() else { return };
    if !outside(&app) {
        return;
    }
    let mark = crate::datadir::dir().join("stay-where-it-is");
    if std::fs::read_to_string(&mark).is_ok_and(|s| s.trim() == app.display().to_string()) {
        return;
    }
    let original = original_of(&app);
    if !ask() {
        let _ = std::fs::write(&mark, app.display().to_string());
        return;
    }
    let dest = PathBuf::from("/Applications/Figaro.app");
    match move_to(&app, original.as_deref(), &dest) {
        Ok(()) => {
            let _ = std::process::Command::new("/usr/bin/open").arg("-n").arg(&dest).spawn();
            crate::ipc::exit_now(0)
        }
        Err(e) => tell_failed(&e),
    }
}

#[cfg(not(target_os = "macos"))]
pub fn offer() {}

#[cfg(target_os = "macos")]
fn alert(message: &str, info: &str, buttons: &[&str]) -> isize {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSAlert, NSApplication, NSApplicationActivationPolicy};
    use objc2_foundation::NSString;
    let Some(mtm) = MainThreadMarker::new() else { return 0 };
    let ns = NSApplication::sharedApplication(mtm);
    ns.setActivationPolicy(NSApplicationActivationPolicy::Regular);
    #[allow(deprecated)]
    ns.activateIgnoringOtherApps(true);
    let a = NSAlert::new(mtm);
    a.setMessageText(&NSString::from_str(message));
    a.setInformativeText(&NSString::from_str(info));
    for b in buttons {
        a.addButtonWithTitle(&NSString::from_str(b));
    }
    // 1000 is the first button
    a.runModal() - 1000
}

#[cfg(target_os = "macos")]
fn ask() -> bool {
    alert(
        crate::tr!("Move Figaro to Applications?"),
        crate::tr!(
            "Figaro is open where it was downloaded. In Applications macOS keeps its permissions, and updates reach it. The copy here goes to the Trash."
        ),
        &[crate::tr!("Move to Applications"), crate::tr!("Not now")],
    ) == 0
}

#[cfg(target_os = "macos")]
fn tell_failed(why: &str) {
    alert(
        crate::tr!("Figaro could not be moved"),
        &crate::trf!(
            "{}\n\nDrag Figaro to Applications in Finder and open it from there.",
            why
        ),
        &["OK"],
    );
}

/// Where the person put the app, when macOS runs it from its hidden copy.
#[cfg(target_os = "macos")]
fn original_of(app: &Path) -> Option<PathBuf> {
    if !app.display().to_string().contains("/AppTranslocation/") {
        return Some(app.to_path_buf());
    }
    use objc2_foundation::{NSString, NSURL};
    type Original = unsafe extern "C" fn(*const NSURL, *mut *const std::ffi::c_void) -> *const NSURL;
    let lib = unsafe { libc::dlopen(c"/System/Library/Frameworks/Security.framework/Security".as_ptr(), libc::RTLD_LAZY) };
    if lib.is_null() {
        return None;
    }
    let sym = unsafe { libc::dlsym(lib, c"SecTranslocateCreateOriginalPathForURL".as_ptr()) };
    if sym.is_null() {
        return None;
    }
    let f: Original = unsafe { std::mem::transmute(sym) };
    let url = NSURL::fileURLWithPath(&NSString::from_str(&app.display().to_string()));
    let out = unsafe { f(&*url, std::ptr::null_mut()) };
    if out.is_null() {
        return None;
    }
    // a CFURL we own: NSURL is the same object
    let out = unsafe { objc2::rc::Retained::from_raw(out as *mut NSURL) }?;
    out.path().map(|p| PathBuf::from(p.to_string()))
}

#[cfg(target_os = "macos")]
fn run(cmd: &str, args: &[&std::ffi::OsStr]) -> Result<(), String> {
    let out = std::process::Command::new(cmd).args(args).output().map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

/// The Trash of this person, with a name not taken yet.
#[cfg(target_os = "macos")]
fn to_trash(p: &Path) -> Result<(), String> {
    let trash = PathBuf::from(std::env::var_os("HOME").ok_or("no home")?).join(".Trash");
    let name = p.file_stem().and_then(|s| s.to_str()).unwrap_or("Figaro");
    let mut to = trash.join(format!("{name}.app"));
    let mut n = 2;
    while to.exists() {
        to = trash.join(format!("{name} {n}.app"));
        n += 1;
    }
    std::fs::rename(p, &to).map_err(|e| e.to_string())
}

#[cfg(target_os = "macos")]
fn move_to(app: &Path, original: Option<&Path>, dest: &Path) -> Result<(), String> {
    use std::ffi::OsStr;
    // an older Figaro there: quit it and put it in the Trash
    if dest.exists() {
        let _ = std::process::Command::new("/usr/bin/pkill").arg("-f").arg(dest.join("Contents/MacOS/")).status();
        if to_trash(dest).is_err() {
            std::fs::remove_dir_all(dest).map_err(|e| e.to_string())?;
        }
    }
    run("/usr/bin/ditto", &[app.as_os_str(), dest.as_os_str()])?;
    // moved by the person, macOS would clear this too; else it hides the copy again
    let _ = run("/usr/bin/xattr", &[OsStr::new("-dr"), OsStr::new("com.apple.quarantine"), dest.as_os_str()]);
    if let Some(o) = original.filter(|o| *o != dest && !o.starts_with("/Volumes/")) {
        let _ = to_trash(o);
    }
    Ok(())
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    #[test]
    fn downloads_and_disks_are_outside_applications_are_not() {
        assert!(outside(Path::new("/Users/a/Downloads/Figaro.app")));
        assert!(outside(Path::new("/private/var/folders/x/T/AppTranslocation/1/d/Figaro.app")));
        assert!(outside(Path::new("/Volumes/Figaro/Figaro.app")));
        assert!(!outside(Path::new("/Applications/Figaro.app")));
        assert!(!outside(Path::new("/Users/a/Applications/Figaro.app")));
        // a build next to the sources is left alone
        assert!(!outside(Path::new("/Users/a/src/figaro/app/dist/Figaro.app")));
    }

    #[test]
    fn a_move_copies_the_whole_app_without_quarantine() {
        let root = std::env::temp_dir().join(format!("figaro-move-{}", std::process::id()));
        let from = root.join("Downloads/Figaro.app");
        std::fs::create_dir_all(from.join("Contents/MacOS")).unwrap();
        std::fs::write(from.join("Contents/MacOS/figaro"), b"x").unwrap();
        let dest = root.join("Applications/Figaro.app");
        std::fs::create_dir_all(dest.parent().unwrap()).unwrap();
        move_to(&from, None, &dest).unwrap();
        assert_eq!(std::fs::read(dest.join("Contents/MacOS/figaro")).unwrap(), b"x");
        assert!(from.exists(), "the original is left when it is not named");
        let _ = std::fs::remove_dir_all(&root);
    }
}
