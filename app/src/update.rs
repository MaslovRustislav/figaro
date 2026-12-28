//! Keeping the installed program current from the program's site: `latest.json` there names
//! the newest version and the archives it has, `SHA256SUMS.txt` their checksums. A newer one
//! is fetched in the background and checked; one click in the menu bar panel puts it in place
//! and starts it. `FIGARO_UPDATE_URL` points to another place with the same files.
//!
//! What goes in: the archive has the checksum the site gives, the program in it is
//! signed by the same certificate or the same Developer ID team as this one, and it is the version the release
//! says. A copy whose signature says nothing of who signed it (ad hoc) does not update.
//! On Windows the program is not signed: an installed copy (the one setup put in place)
//! fetches the setup of the new version, checks its checksum and runs it without a window,
//! then starts again. A copy taken from the archive says that there is a newer version.

use crate::{tr, trf};
use serde_json::Value;
use std::path::{Path, PathBuf};
#[cfg(any(target_os = "macos", windows))]
use std::process::Command;
use std::time::Duration;

/// Where `latest.json`, `SHA256SUMS.txt` and the archives are.
const SITE: &str = "https://figaro.md/update";
const ASK_TIMEOUT: Duration = Duration::from_secs(30);
#[cfg(any(target_os = "macos", windows))]
const FETCH_TIMEOUT: Duration = Duration::from_secs(15 * 60);
/// No release is this large: something else came.
const MAX_BYTES: u64 = 400 * 1024 * 1024;

/// A release that has an archive for this computer.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Offer {
    pub version: String,
    pub page: String,
    zip_name: String,
}

fn numbers(version: &str) -> Option<Vec<u64>> {
    version.split('.').map(|p| p.parse().ok()).collect()
}

/// Is one version later than another? One that cannot be read never is.
fn is_newer(offered: &str, have: &str) -> bool {
    matches!((numbers(offered), numbers(have)), (Some(a), Some(b)) if a > b)
}

fn archive_name(version: &str) -> String {
    let arm = cfg!(target_arch = "aarch64");
    let system = if cfg!(windows) { "windows-x64" } else if arm { "macos-arm64" } else { "macos-x64" };
    format!("Figaro-{version}-{system}.zip")
}

/// What `latest.json` says, if the newest version has an archive for this computer:
/// `{"version":"0.4.0","page":"https://…/changelog/","files":["Figaro-0.4.0-macos-arm64.zip"]}`.
fn read_latest(v: &Value) -> Option<Offer> {
    let version = v["version"].as_str()?.trim_start_matches('v').to_string();
    numbers(&version)?;
    let zip_name = archive_name(&version);
    v["files"].as_array()?.iter().any(|f| f == zip_name.as_str()).then_some(())?;
    Some(Offer { page: v["page"].as_str().unwrap_or("").into(), version, zip_name })
}

fn base() -> String {
    std::env::var("FIGARO_UPDATE_URL").unwrap_or_else(|_| SITE.into()).trim_end_matches('/').to_string()
}

#[cfg(any(target_os = "macos", windows, test))]
/// The checksum of `name` in what `sha256sum` wrote.
fn sum_of(list: &str, name: &str) -> Option<String> {
    let sum = list.lines().filter_map(|l| l.split_once(char::is_whitespace)).find(|(_, n)| n.trim_start().trim_start_matches('*') == name)?.0.to_lowercase();
    (sum.len() == 64 && sum.bytes().all(|b| b.is_ascii_hexdigit())).then_some(sum)
}

/// GETs the file `name` of the site into `to`.
fn fetch(name: &str, to: &Path, timeout: Duration) -> Result<(), String> {
    let url = format!("{}/{name}", base());
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(timeout)).http_status_as_error(false).build().into();
    let mut r = agent.get(&url).header("User-Agent", "figaro").call().map_err(|e| e.to_string())?;
    match r.status().as_u16() {
        200 => {
            let mut body = r.body_mut().with_config().limit(MAX_BYTES).reader();
            let mut file = std::fs::File::create(to).map_err(|e| format!("{}: {}", to.display(), e))?;
            std::io::copy(&mut body, &mut file).map(drop).map_err(|e| e.to_string())
        }
        404 => Err(none_yet().to_string()),
        s => Err(format!("{url}: {s}")),
    }
}

/// A folder of this process's own for what comes; gone with `Drop`, unless kept.
struct Room(PathBuf, bool);

impl Room {
    fn new() -> Result<Room, String> {
        let dir = crate::datadir::dir().join("update").join(std::process::id().to_string());
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {}", dir.display(), e))?;
        Ok(Room(dir, false))
    }
}

impl Drop for Room {
    fn drop(&mut self) {
        if !self.1 {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}

fn latest(room: &Room) -> Result<Option<Offer>, String> {
    let to = room.0.join("release.json");
    fetch("latest.json", &to, ASK_TIMEOUT)?;
    let text = std::fs::read_to_string(&to).map_err(|e| e.to_string())?;
    Ok(read_latest(&serde_json::from_str(&text).map_err(|e| e.to_string())?))
}

#[cfg(target_os = "macos")]
pub use mac::{install, ready, watch};

#[cfg(windows)]
mod win {
    use super::*;
    use std::os::windows::process::CommandExt;
    use std::process::Stdio;

    /// Ends every process of the installed program, runs the setup of the new version
    /// without a window and starts the program again. The setup keeps the folder and puts
    /// the old files back if it fails, so the program starts either way.
    const SWAP: &str = r#"
$d = $env:FIGARO_DIR.TrimEnd('\') + '\'
for ($n = 0; $n -lt 100; $n++) {
  $p = @(Get-Process -ErrorAction SilentlyContinue | Where-Object { $_.Path -and $_.Path.StartsWith($d, [StringComparison]::OrdinalIgnoreCase) })
  if ($p.Count -eq 0) { break }
  if ($n -ge 3) { $p | Stop-Process -Force -ErrorAction SilentlyContinue }
  Start-Sleep -Milliseconds 100
}
Start-Process -FilePath $env:FIGARO_SETUP -ArgumentList '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/SP-' -Wait
Start-Process -FilePath ($d + 'Figaro Desktop.exe') -WorkingDirectory $d
Remove-Item -Recurse -Force (Split-Path $env:FIGARO_SETUP) -ErrorAction SilentlyContinue
"#;

    /// The folder of the installed program: a release build that setup put in place.
    pub(super) fn installed() -> Option<PathBuf> {
        option_env!("FIGARO_VERSION")?;
        let dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
        // Inno Setup leaves its uninstaller next to what it installed
        dir.join("unins000.exe").exists().then_some(dir)
    }

    pub(super) fn setup_name(version: &str) -> String {
        format!("Figaro-{version}-windows-x64-setup.exe")
    }

    /// The SHA-256 of a file in what `certutil -hashfile` printed.
    pub(super) fn sum_in(said: &str) -> Option<String> {
        said.lines().map(|l| l.split_whitespace().collect::<String>().to_lowercase()).find(|l| l.len() == 64 && l.bytes().all(|b| b.is_ascii_hexdigit()))
    }

    /// Fetches the setup and checks its checksum; it is left in `room`.
    fn bring(o: &Offer, room: &Room) -> Result<PathBuf, String> {
        let (setup, sums) = (room.0.join(setup_name(&o.version)), room.0.join("sums.txt"));
        fetch("SHA256SUMS.txt", &sums, FETCH_TIMEOUT)?;
        let want = std::fs::read_to_string(&sums).ok().and_then(|l| sum_of(&l, &setup_name(&o.version))).ok_or("no checksum for the setup")?;
        fetch(&setup_name(&o.version), &setup, FETCH_TIMEOUT)?;
        let got = Command::new("certutil").args(["-hashfile"]).arg(&setup).arg("SHA256").creation_flags(CREATE_NO_WINDOW).output().map_err(|e| e.to_string())?;
        if sum_in(&String::from_utf8_lossy(&got.stdout)).as_deref() != Some(want.as_str()) {
            return Err(tr!("the archive came damaged").into());
        }
        Ok(setup)
    }

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;

    /// In a group of its own, as it outlives us.
    fn swap(setup: &Path, dir: &Path) -> Result<(), String> {
        let mut c = Command::new("powershell.exe");
        c.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-WindowStyle", "Hidden", "-Command", SWAP]);
        c.env("FIGARO_SETUP", setup).env("FIGARO_DIR", dir).creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP);
        c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map(drop).map_err(|e| e.to_string())
    }

    /// The button and `figaro update --install`.
    pub(super) fn by_hand(o: &Offer, dir: &Path) -> Result<(), String> {
        if crate::engine::daemon::busy() {
            return Err(tr!("a task is being done: try again when it is over").into());
        }
        let probe = dir.join(format!("update-{}", std::process::id()));
        std::fs::write(&probe, b"").map_err(|_| trf!("no right to write to the folder with {}", dir.display()))?;
        let _ = std::fs::remove_file(&probe);
        let mut room = Room::new()?;
        let setup = bring(o, &room)?;
        swap(&setup, dir)?;
        room.1 = true;
        Ok(())
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use super::*;
    use std::process::Stdio;
    use std::sync::Mutex;

    const FIRST_LOOK: Duration = Duration::from_secs(60);
    const LOOK_EVERY: Duration = Duration::from_secs(6 * 60 * 60);

    /// Checked and unpacked, waiting for the click: its version and where it lies.
    static READY: Mutex<Option<(String, PathBuf)>> = Mutex::new(None);

    /// $1 the update, $2 the installed program, $3 what starts a program. Every process of
    /// the installed program ends first: the window, the ear, the pilot and the engine. If
    /// the new one cannot be put in place, the old one comes back.
    const SWAP: &str = r#"
export EXE="$2/Contents/MacOS/figaro"
running() { /bin/ps -axo pid=,comm= | /usr/bin/awk '{ p = $1; sub(/^ *[0-9]+ /, ""); if ($0 == ENVIRON["EXE"]) print p }'; }
n=0
while pids="$(running)"; [ -n "$pids" ]; do
  n=$((n + 1))
  [ "$n" -gt 100 ] && exit 1
  if [ "$n" -gt 50 ]; then kill -9 $pids; else kill $pids; fi 2>/dev/null
  sleep 0.1
done
old="$2.old-$$"
if mv "$2" "$old"; then
  if mv "$1" "$2"; then rm -rf "$old"; else rm -rf "$2"; mv "$old" "$2"; fi
fi
rm -rf "$(dirname "$1")"
"$3" "$2"
"#;

    /// Versions 0.4.5–0.4.12 went out without their icon, and Finder and the Dock keep
    /// what they once saw of a program. Once per version, this copy has macOS look at it again,
    /// so the icon shows after an update too.
    fn show_icon(app: &Path) {
        let Some(v) = version_of(app) else { return };
        let mark = crate::datadir::dir().join("icon-shown");
        if std::fs::read_to_string(&mark).is_ok_and(|m| m.trim() == v) || !app.join("Contents/Resources/AppIcon.icns").exists() {
            return;
        }
        // a new date on the bundle makes Finder draw it anew
        let _ = Command::new("/usr/bin/touch").arg(app).status();
        let _ = Command::new("/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister")
            .arg("-f")
            .arg(app)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        let _ = std::fs::write(mark, v);
    }

    /// The installed program this process belongs to. None for a bare build, and for a copy
    /// macOS runs from a read-only place until it is moved to Applications.
    pub(super) fn installed() -> Option<PathBuf> {
        let exe = std::env::current_exe().ok()?.canonicalize().ok()?;
        let app = exe.ancestors().find(|p| p.extension().is_some_and(|e| e == "app"))?;
        // the app `cargo install` made: the next `cargo install` updates it
        (!app.to_string_lossy().contains("/AppTranslocation/") && !crate::ownapp::made_here(app)).then(|| app.to_path_buf())
    }

    pub(super) fn version_of(app: &Path) -> Option<String> {
        let o = Command::new("/usr/libexec/PlistBuddy").args(["-c", "Print :CFBundleShortVersionString"]).arg(app.join("Contents/Info.plist")).output().ok()?;
        o.status.success().then(|| String::from_utf8_lossy(&o.stdout).trim().to_string())
    }

    /// What a program has to be signed as to pass for `app`; None if its signature does not
    /// name a certificate: anyone could make another such.
    pub(super) fn signer_of(app: &Path) -> Option<String> {
        let o = Command::new("/usr/bin/codesign").args(["-d", "-r-"]).arg(app).output().ok()?;
        let said = String::from_utf8_lossy(&o.stdout).into_owned();
        requirement_in(&said)
    }

    pub(super) fn requirement_in(said: &str) -> Option<String> {
        let r = said.lines().find_map(|l| l.trim_start_matches("# ").strip_prefix("designated => "))?.trim();
        (r.contains("identifier ") && r.contains("certificate ")).then(|| r.to_string())
    }

    pub(super) fn signed_as(app: &Path, requirement: &str) -> bool {
        let c = Command::new("/usr/bin/codesign").args(["--verify", "--deep", "--strict"]).arg(format!("-R={requirement}")).arg(app).stderr(Stdio::null()).status();
        c.is_ok_and(|s| s.success())
    }

    /// Fetches the release, checks it and leaves the program in `room`.
    pub(super) fn bring(o: &Offer, app: &Path, room: &Room) -> Result<PathBuf, String> {
        let signer = signer_of(app).ok_or(tr!("this copy is signed ad hoc, so an update cannot be told from a forgery: install the new version by hand"))?;
        // next to it the new one will go
        let probe = app.with_extension(format!("update-{}", std::process::id()));
        std::fs::write(&probe, b"").map_err(|_| trf!("no right to write to the folder with {}", app.display()))?;
        let _ = std::fs::remove_file(&probe);
        let (zip, sums) = (room.0.join("update.zip"), room.0.join("sums.txt"));
        fetch("SHA256SUMS.txt", &sums, FETCH_TIMEOUT)?;
        let want = std::fs::read_to_string(&sums).ok().and_then(|l| sum_of(&l, &o.zip_name)).ok_or("no checksum for the archive")?;
        fetch(&o.zip_name, &zip, FETCH_TIMEOUT)?;
        let got = Command::new("/usr/bin/shasum").args(["-a", "256"]).arg(&zip).output().map_err(|e| e.to_string())?;
        if String::from_utf8_lossy(&got.stdout).split_whitespace().next().map(|s| s.trim_start_matches('\\')) != Some(want.as_str()) {
            return Err(tr!("the archive came damaged").into());
        }
        let into = room.0.join("new");
        let done = Command::new("/usr/bin/ditto").args(["-x", "-k"]).arg(&zip).arg(&into).stderr(Stdio::null()).status();
        let _ = std::fs::remove_file(&zip);
        let new = into.join("Figaro.app");
        if !done.is_ok_and(|s| s.success()) || !new.is_dir() {
            return Err(tr!("there is no Figaro in the archive").into());
        }
        if !signed_as(&new, &signer) {
            return Err(tr!("the new version is signed by somebody else").into());
        }
        // an old one, signed as it should be, under a new number
        if version_of(&new).as_deref() != Some(o.version.as_str()) {
            return Err(tr!("the archive holds another version").into());
        }
        Ok(new)
    }

    /// Looks for a newer release now and then, in the process that has the menu bar icon.
    pub fn watch() {
        let Some(app) = installed().filter(|a| signer_of(a).is_some()) else { return };
        show_icon(&app);
        let left = crate::datadir::dir().join("update");
        let _ = std::fs::remove_dir_all(left);
        std::thread::spawn(move || {
            let mut kept: Option<Room> = None;
            let mut wait = FIRST_LOOK;
            loop {
                std::thread::sleep(wait);
                wait = LOOK_EVERY;
                if let Err(e) = look(&app, &mut kept) {
                    eprintln!("update: {e}");
                }
            }
        });
    }

    fn look(app: &Path, kept: &mut Option<Room>) -> Result<(), String> {
        let have = READY.lock().unwrap().as_ref().map(|(v, _)| v.clone()).or_else(|| version_of(app)).ok_or("no version")?;
        // what waits lies in a room of the same name: nothing new is put there before it is known to be newer
        let asked = Room(crate::datadir::dir().join("update").join("look"), false);
        std::fs::create_dir_all(&asked.0).map_err(|e| e.to_string())?;
        let Some(o) = latest(&asked)?.filter(|o| is_newer(&o.version, &have)) else { return Ok(()) };
        *READY.lock().unwrap() = None;
        *kept = None;
        let room = Room::new()?;
        let new = bring(&o, app, &room)?;
        eprintln!("update: {} is ready", o.version);
        *kept = Some(room);
        *READY.lock().unwrap() = Some((o.version, new));
        Ok(())
    }

    /// The version one click away.
    pub fn ready() -> Option<String> {
        READY.lock().unwrap().as_ref().map(|(v, _)| v.clone())
    }

    /// Puts what is ready in place and starts it. This process ends with the rest.
    pub fn install() {
        let (Some(app), Some((v, new))) = (installed(), READY.lock().unwrap().take()) else { return };
        match swap(&new, &app, "/usr/bin/open") {
            Ok(_) => eprintln!("update: putting {v} in place"),
            Err(e) => eprintln!("update: {e}"),
        }
    }

    /// In a group of its own, as it outlives us.
    pub(super) fn swap(new: &Path, app: &Path, opener: &str) -> Result<std::process::Child, String> {
        use std::os::unix::process::CommandExt;
        let mut c = Command::new("/bin/sh");
        c.args(["-c", SWAP, "swap"]).arg(new).arg(app).arg(opener).process_group(0);
        c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|e| e.to_string())
    }

    /// `figaro update --install`.
    pub(super) fn by_hand(o: &Offer, app: &Path) -> Result<(), String> {
        if crate::engine::daemon::busy() {
            return Err(tr!("a task is being done: try again when it is over").into());
        }
        let mut room = Room::new()?;
        let new = bring(o, app, &room)?;
        swap(&new, app, "/usr/bin/open")?;
        room.1 = true;
        Ok(())
    }
}

/// The version of this copy; a build made by hand has none.
pub fn mine() -> Option<String> {
    #[cfg(target_os = "macos")]
    return mac::installed().and_then(|a| mac::version_of(&a));
    #[cfg(not(target_os = "macos"))]
    option_env!("FIGARO_VERSION").map(str::to_string) // set by the release build
}

/// There is nothing to compare with: no release, or none that this computer may see.
pub fn none_yet() -> &'static str {
    tr!("no version is published on the site yet")
}

/// A page of the program's repository.
pub fn page(path: &str) -> String {
    format!("{}/blob/main/{path}", env!("CARGO_PKG_REPOSITORY"))
}

/// For the window: the latest release, if it is later than this copy or nobody knows what this copy is.
pub fn newer() -> Result<Option<Offer>, String> {
    let have = mine();
    let found = Room::new().and_then(|r| latest(&r))?;
    Ok(found.filter(|o| have.is_none_or(|h| is_newer(&o.version, &h))))
}

/// Whether this copy can put a new one in its own place.
pub fn can_install() -> bool {
    #[cfg(target_os = "macos")]
    return mac::installed().is_some_and(|a| mac::signer_of(&a).is_some());
    #[cfg(windows)]
    return win::installed().is_some();
    #[cfg(not(any(target_os = "macos", windows)))]
    false
}

/// Fetches the release, checks it and puts it in place; this process ends soon after.
#[cfg(target_os = "macos")]
pub fn put(o: &Offer) -> Result<(), String> {
    let app = mac::installed().ok_or(tr!("this copy cannot update itself"))?;
    mac::by_hand(o, &app)
}

/// Fetches the setup, checks it and runs it; this process ends soon after.
#[cfg(windows)]
pub fn put(o: &Offer) -> Result<(), String> {
    let dir = win::installed().ok_or(tr!("this copy cannot update itself"))?;
    win::by_hand(o, &dir)
}

/// `figaro update [--install]`: is there a newer version, and put it in place.
pub fn run(args: &[String]) -> i32 {
    let install = args.iter().any(|a| a == "--install");
    let have = mine();
    let offer = match Room::new().and_then(|r| latest(&r)) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    let Some(o) = offer else {
        println!("{}", tr!("The latest release has nothing for this computer."));
        return 0;
    };
    let mine = have.clone().unwrap_or_else(|| tr!("unknown").into());
    if have.as_ref().is_some_and(|h| !is_newer(&o.version, h)) {
        println!("{}", trf!("Up to date: {}.", mine));
        return 0;
    }
    println!("{}", trf!("The latest version is {}, this one: {}. {}", o.version, mine, o.page));
    if !install {
        return 0;
    }
    #[cfg(target_os = "macos")]
    if let Some(app) = mac::installed() {
        return match mac::by_hand(&o, &app) {
            Ok(()) => {
                println!("{}", tr!("Checked. Figaro now restarts in the new version."));
                0
            }
            Err(e) => {
                eprintln!("{e}");
                1
            }
        };
    }
    #[cfg(windows)]
    if let Some(dir) = win::installed() {
        return match win::by_hand(&o, &dir) {
            Ok(()) => {
                println!("{}", tr!("Checked. Figaro now restarts in the new version."));
                0
            }
            Err(e) => {
                eprintln!("{e}");
                1
            }
        };
    }
    #[cfg(target_os = "macos")]
    if crate::identity::bundle_path().is_some_and(|a| crate::ownapp::made_here(&a)) {
        eprintln!("{}", tr!("Installed with cargo: `cargo install figaro` puts the new version in place."));
        return 1;
    }
    eprintln!("{}", tr!("This copy cannot update itself: take the archive from the page above."));
    1
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_a_later_version_is_newer() {
        assert!(is_newer("0.10.0", "0.9.9") && is_newer("1.0.0", "0.9.9"));
        for (a, b) in [("0.3.8", "0.3.8"), ("0.3.7", "0.3.8"), ("0.4.0-beta", "0.3.8"), ("", "0.3.8"), ("0.4.0", "?")] {
            assert!(!is_newer(a, b), "{a} {b}");
        }
    }

    #[test]
    fn a_version_needs_the_archive_for_this_computer() {
        let zip = archive_name("0.4.0");
        let r = json!({"version": "0.4.0", "page": "https://x/changelog/", "files": ["other.zip", zip]});
        let o = read_latest(&r).unwrap();
        assert_eq!((o.version.as_str(), o.zip_name.as_str(), o.page.as_str()), ("0.4.0", zip.as_str(), "https://x/changelog/"));
        for (key, v) in [("version", json!("nightly")), ("files", json!(["other.zip"])), ("files", json!(null))] {
            let mut bad = r.clone();
            bad[key] = v;
            assert_eq!(read_latest(&bad), None, "{key}");
        }
    }

    #[test]
    fn a_checksum_is_taken_for_the_very_name() {
        let (a, b) = ("a".repeat(64), "B".repeat(64));
        let list = format!("{a}  Figaro-0.4.0-macos-x64.zip\n{b} *Figaro-0.4.0-macos-arm64.zip\nshort  x.zip\n");
        assert_eq!(sum_of(&list, "Figaro-0.4.0-macos-arm64.zip"), Some("b".repeat(64)));
        assert_eq!(sum_of(&list, "x.zip"), None);
        assert_eq!(sum_of(&list, "arm64.zip"), None);
    }

    #[cfg(windows)]
    #[test]
    fn certutil_says_the_checksum_on_a_line_of_its_own() {
        let said = "SHA256 hash of C:\\x\\Figaro-0.4.20-windows-x64-setup.exe:\r\nab cd ef 01 23 45 67 89 ab cd ef 01 23 45 67 89 ab cd ef 01 23 45 67 89 ab cd ef 01 23 45 67 89\r\nCertUtil: -hashfile command completed successfully.\r\n";
        assert_eq!(win::sum_in(said).as_deref(), Some("abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789"));
        assert_eq!(win::sum_in("CertUtil: error"), None);
        assert_eq!(win::setup_name("0.4.20"), "Figaro-0.4.20-windows-x64-setup.exe");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_signature_without_a_certificate_is_nobodys() {
        let ours = "# designated => identifier \"app.x\" and certificate leaf = H\"0a\"";
        assert_eq!(mac::requirement_in(ours).as_deref(), Some("identifier \"app.x\" and certificate leaf = H\"0a\""));
        assert!(mac::requirement_in(ours.trim_start_matches("# ")).is_some());
        // a Developer ID names the team, so a renewed certificate still passes
        let team = "designated => identifier \"app.x\" and anchor apple generic and certificate 1[field.1.2] /* exists */ and certificate leaf[subject.OU] = ABCDE12345";
        assert_eq!(mac::requirement_in(team).as_deref(), team.strip_prefix("designated => "));
        assert_eq!(mac::requirement_in("# designated => identifier \"app.x\""), None);
        assert_eq!(mac::requirement_in("# designated => cdhash H\"0a\""), None);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_new_one_takes_the_place_of_the_running_one() {
        let dir = std::env::temp_dir().join(format!("figaro update-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let app = |at: &Path, says: &str| {
            std::fs::create_dir_all(at.join("Contents/MacOS")).unwrap();
            std::fs::write(at.join("version"), says).unwrap();
            // `sleep` under the program's name, so that it is one of its processes
            std::fs::copy("/bin/sleep", at.join("Contents/MacOS/figaro")).unwrap();
        };
        // no «.app»: macOS would tell the person that this Figaro is damaged
        let (old, new) = (dir.join("My Apps/Figaro"), dir.join("room/Figaro"));
        app(&old, "old");
        app(&new, "new");
        let mut runs = Command::new(old.join("Contents/MacOS/figaro")).arg("60").spawn().unwrap();
        // the process ends only for its parent to see it
        let waits = std::thread::spawn(move || runs.wait().unwrap());
        assert!(mac::swap(&new, &old, "/usr/bin/true").unwrap().wait().unwrap().success());
        assert!(!waits.join().unwrap().success(), "it was told to end");
        assert_eq!(std::fs::read_to_string(old.join("version")).unwrap(), "new");
        assert!(!dir.join("room").exists());
        // nothing to put there: the installed one stays
        assert!(mac::swap(&dir.join("room/none/Figaro"), &old, "/usr/bin/true").unwrap().wait().unwrap().success());
        assert_eq!(std::fs::read_to_string(old.join("version")).unwrap(), "new");
        assert_eq!(std::fs::read_dir(dir.join("My Apps")).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The whole way against a site in FIGARO_UPDATE_URL, for a copy of the program in
    /// FIGARO_UPDATE_APP, which is replaced but not started.
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "needs a signed copy of the program and a site with a newer one"]
    fn a_release_is_fetched_checked_and_put_in_place() {
        let app = PathBuf::from(std::env::var("FIGARO_UPDATE_APP").unwrap());
        let room = Room::new().unwrap();
        let o = latest(&room).unwrap().unwrap();
        assert!(is_newer(&o.version, &mac::version_of(&app).unwrap()));
        let new = mac::bring(&o, &app, &room).unwrap_or_else(|e| panic!("refused: {e}"));
        assert!(mac::swap(&new, &app, "/usr/bin/true").unwrap().wait().unwrap().success());
        assert_eq!(mac::version_of(&app), Some(o.version));
    }
}
