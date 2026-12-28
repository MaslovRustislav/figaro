//! `cargo install figaro` leaves a bare program in `~/.cargo/bin`. macOS gives its permissions
//! (Accessibility, Screen Recording, the microphone) to an app, and keeps them across a new
//! version only for one signed the same way. So a program started outside any app makes
//! `Figaro.app` of itself in `~/Applications` once, signs it with a certificate of this Mac that
//! stays the same, and from then on every `figaro` runs the copy inside it. A newer
//! `cargo install` puts the new program in its place and signs it with the same certificate:
//! what was allowed stays allowed.
//!
//! A `Figaro.app` this did not make (the one from figaro.md) is never touched: it is used.

use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The Info.plist build.rs made, with this version.
const PLIST: &str = include_str!(concat!(env!("OUT_DIR"), "/Info.plist"));
/// In an app made here: which program it was made of, and when that program was built.
const MARK: &str = "Contents/Resources/made-from";
/// Set, the program runs where it is and makes no app.
const STAY: &str = "FIGARO_NO_APP";
const CERT: &str = "Figaro Local Signing";
/// It guards nothing secret: the keychain only keeps its key apart from the person's own.
const KEYCHAIN_PASS: &str = "figaro-local";

/// Run the same command in Figaro.app when this program is not in one. Returns only when it
/// stays here: in an app already, a build next to the sources, or the app could not be made.
pub fn forward(args: &[String]) {
    if std::env::var_os(STAY).is_some() || args.iter().any(|a| a == "--make-icon") {
        return;
    }
    let Some(exe) = std::env::current_exe().ok().and_then(|e| e.canonicalize().ok()) else { return };
    if crate::identity::bundle_path().is_some() || exe.components().any(|c| c.as_os_str() == "target") {
        return;
    }
    let Some(home) = dirs::home_dir() else { return };
    let app = match place(&exe, &system_applications(), &home.join("Applications")) {
        Ok(app) => app,
        Err(e) => {
            eprintln!("Figaro.app: {e}");
            return;
        }
    };
    let err = Command::new(app.join("Contents/MacOS/figaro")).args(args.iter().skip(1)).exec();
    eprintln!("{}: {err}", app.display());
}

/// Where apps for everyone are: `/Applications`; a test points it elsewhere.
fn system_applications() -> PathBuf {
    std::env::var_os("FIGARO_APPLICATIONS_DIR").map(PathBuf::from).unwrap_or_else(|| "/Applications".into())
}

/// The app made here, by its mark.
pub fn made_here(app: &Path) -> bool {
    app.join(MARK).is_file()
}

fn runs(app: &Path) -> bool {
    app.join("Contents/MacOS/figaro").is_file()
}

/// Which Figaro.app runs the commands: the one from the site in Applications, then one the
/// person put in `~/Applications`, then the one made here, made or brought up to date first.
fn place(exe: &Path, system: &Path, mine: &Path) -> Result<PathBuf, String> {
    let theirs = system.join("Figaro.app");
    if runs(&theirs) && !made_here(&theirs) {
        if let Some(v) = version_in(&theirs).filter(|v| v != env!("CARGO_PKG_VERSION")) {
            eprintln!("{}", crate::trf!("Figaro {} in {} does the work, not this {}.", v, theirs.display(), env!("CARGO_PKG_VERSION")));
        }
        return Ok(theirs);
    }
    let app = mine.join("Figaro.app");
    if runs(&app) && !made_here(&app) {
        return Ok(app);
    }
    let from = made_from(exe)?;
    if runs(&app) && std::fs::read_to_string(app.join(MARK)).is_ok_and(|m| m == from) {
        return Ok(app);
    }
    make(exe, &app, &from)?;
    Ok(app)
}

/// The program's path, size and build time: another `cargo install` changes them.
fn made_from(exe: &Path) -> Result<String, String> {
    let m = std::fs::metadata(exe).map_err(|e| e.to_string())?;
    let when = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos());
    Ok(format!("{}\n{}\n{}\n", exe.display(), m.len(), when))
}

fn version_in(app: &Path) -> Option<String> {
    let plist = std::fs::read_to_string(app.join("Contents/Info.plist")).ok()?;
    let after = plist.split("<key>CFBundleShortVersionString</key>").nth(1)?;
    let value = after.split("<string>").nth(1)?.split("</string>").next()?;
    Some(value.trim().to_string())
}

/// Builds the app beside its place, signs it and puts it there in one move; an older one made
/// here gives its icon and goes.
fn make(exe: &Path, app: &Path, from: &str) -> Result<(), String> {
    let dir = app.parent().ok_or("no folder")?;
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let new = dir.join(format!(".Figaro.app.new-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&new);
    let made = fill(exe, &new, app, from).and_then(|_| sign(&new));
    let signed = match made {
        Ok(how) => how,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&new);
            return Err(e);
        }
    };
    let old = dir.join(format!(".Figaro.app.old-{}", std::process::id()));
    if app.exists() {
        std::fs::rename(app, &old).map_err(|e| format!("{}: {e}", app.display()))?;
    }
    if let Err(e) = std::fs::rename(&new, app) {
        let _ = std::fs::remove_dir_all(&new);
        // another `figaro` started at the same moment was first
        if runs(app) {
            let _ = std::fs::remove_dir_all(&old);
            return Ok(());
        }
        let _ = std::fs::rename(&old, app);
        return Err(format!("{}: {e}", app.display()));
    }
    let _ = std::fs::remove_dir_all(&old);
    // Finder and Spotlight learn of it now, not at the next login
    let _ = Command::new("/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister")
        .arg("-f")
        .arg(app)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    eprintln!("{} ({signed})", crate::trf!("Made {}: Figaro runs from there.", app.display()));
    Ok(())
}

/// What bundle.sh puts into Figaro.app: the program, Info.plist with its Russian reasons, the icon.
fn fill(exe: &Path, new: &Path, old: &Path, from: &str) -> Result<(), String> {
    let io = |what: &Path, e: std::io::Error| format!("{}: {e}", what.display());
    let contents = new.join("Contents");
    let res = contents.join("Resources");
    for d in [contents.join("MacOS"), res.join("en.lproj"), res.join("ru.lproj")] {
        std::fs::create_dir_all(&d).map_err(|e| io(&d, e))?;
    }
    let to = contents.join("MacOS/figaro");
    std::fs::copy(exe, &to).map_err(|e| io(&to, e))?;
    std::fs::write(contents.join("Info.plist"), PLIST).map_err(|e| io(&contents, e))?;
    std::fs::write(res.join("ru.lproj/InfoPlist.strings"), reasons(lang::Lang::Russian)).map_err(|e| io(&res, e))?;
    let icon = res.join("AppIcon.icns");
    if std::fs::copy(old.join("Contents/Resources/AppIcon.icns"), &icon).is_err() {
        if let Err(e) = make_icon(&to, &icon) {
            eprintln!("figaro: no icon: {e}");
        }
    }
    std::fs::write(res.join("made-from"), from).map_err(|e| io(&res, e))
}

/// The reasons macOS shows when it asks, in one language: `InfoPlist.strings`.
fn reasons(lang: lang::Lang) -> String {
    let quote = |s: &str| format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""));
    lang::map_of(lang, "bundle.info_plist").iter().map(|(k, v)| format!("{} = {};\n", quote(k), quote(v))).collect()
}

/// Figaro's face in every size macOS asks for, as bundle.sh makes it.
fn make_icon(figaro: &Path, icns: &Path) -> Result<(), String> {
    let work = icns.with_extension("work");
    let set = work.join("AppIcon.iconset");
    std::fs::create_dir_all(&set).map_err(|e| e.to_string())?;
    let png = work.join("icon.png");
    let done = (|| {
        run(Command::new(figaro).arg("--make-icon").arg(&png))?;
        for s in [16, 32, 128, 256, 512] {
            for (scale, name) in [(1, format!("icon_{s}x{s}.png")), (2, format!("icon_{s}x{s}@2x.png"))] {
                let px = (s * scale).to_string();
                run(Command::new("/usr/bin/sips").args(["-z", &px, &px]).arg(&png).arg("--out").arg(set.join(name)))?;
            }
        }
        run(Command::new("/usr/bin/iconutil").args(["-c", "icns"]).arg(&set).arg("-o").arg(icns)).map(|_| ())
    })();
    let _ = std::fs::remove_dir_all(&work);
    done
}

fn run(c: &mut Command) -> Result<String, String> {
    let out = c.stdin(Stdio::null()).output().map_err(|e| format!("{:?}: {e}", c.get_program()))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(format!("{:?}: {}", c.get_program(), String::from_utf8_lossy(&out.stderr).trim()))
    }
}

/// As bundle.sh signs: an identity named in FIGARO_SIGN_IDENTITY ("-" for ad-hoc), otherwise
/// a certificate of this Mac made once, otherwise ad-hoc with a requirement of the name only.
fn sign(app: &Path) -> Result<&'static str, String> {
    let codesign = |extra: &[&std::ffi::OsStr]| {
        run(Command::new("/usr/bin/codesign").args(["--force", "--deep", "--identifier", crate::identity::BUNDLE]).args(extra).arg(app)).map(|_| ())
    };
    match std::env::var("FIGARO_SIGN_IDENTITY").ok().filter(|s| !s.is_empty()) {
        Some(id) if id != "-" => return codesign(&["--sign".as_ref(), id.as_ref()]).map(|_| "identity"),
        Some(_) => {}
        None => match local_identity() {
            Ok((kc, sha)) => match codesign(&["--keychain".as_ref(), kc.as_os_str(), "--sign".as_ref(), sha.as_ref()]) {
                Ok(()) => return Ok("local certificate"),
                Err(e) => eprintln!("figaro: {e}"),
            },
            Err(e) => eprintln!("figaro: {e}"),
        },
    }
    let req = format!("=designated => identifier \"{}\"", crate::identity::BUNDLE);
    codesign(&["--sign".as_ref(), "-".as_ref(), "--requirements".as_ref(), req.as_ref()]).map(|_| "ad-hoc")
}

/// The certificate in a keychain of its own in Figaro's folder, made on the first need: the
/// keychain and the trust settings of the person are not touched, so macOS asks nothing.
/// Returns the keychain and the certificate's SHA-1.
fn local_identity() -> Result<(PathBuf, String), String> {
    let dir = crate::datadir::dir().join("signing");
    let kc = dir.join("figaro.keychain-db");
    let sha = |kc: &Path| -> Option<String> {
        let out = run(Command::new("/usr/bin/security").args(["find-certificate", "-c", CERT, "-Z"]).arg(kc)).ok()?;
        out.lines().find_map(|l| l.strip_prefix("SHA-1 hash: ")).map(|s| s.trim().to_string())
    };
    if !kc.exists() || sha(&kc).is_none() {
        make_identity(&dir, &kc)?;
    }
    run(Command::new("/usr/bin/security").args(["unlock-keychain", "-p", KEYCHAIN_PASS]).arg(&kc))?;
    let found = sha(&kc).ok_or("no certificate in the keychain")?;
    Ok((kc, found))
}

fn make_identity(dir: &Path, kc: &Path) -> Result<(), String> {
    use std::os::unix::fs::DirBuilderExt;
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir).map_err(|e| e.to_string())?;
    let tmp = dir.join(format!("new-{}", std::process::id()));
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&tmp).map_err(|e| e.to_string())?;
    let done = (|| {
        let cfg = tmp.join("cfg");
        std::fs::write(
            &cfg,
            format!("[req]\ndistinguished_name = dn\nx509_extensions = ext\nprompt = no\n[dn]\nCN = {CERT}\n[ext]\nbasicConstraints = critical,CA:false\nkeyUsage = critical,digitalSignature\nextendedKeyUsage = critical,codeSigning\n"),
        )
        .map_err(|e| e.to_string())?;
        let (key, cert, p12) = (tmp.join("key.pem"), tmp.join("cert.pem"), tmp.join("id.p12"));
        run(Command::new("/usr/bin/openssl").args(["req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "3650", "-config"]).arg(&cfg).arg("-keyout").arg(&key).arg("-out").arg(&cert))?;
        let export = |legacy: bool| {
            let mut c = Command::new("/usr/bin/openssl");
            c.args(["pkcs12", "-export"]);
            if legacy {
                c.arg("-legacy");
            }
            c.arg("-inkey").arg(&key).arg("-in").arg(&cert).args(["-name", CERT, "-passout", &format!("pass:{KEYCHAIN_PASS}"), "-out"]).arg(&p12);
            run(&mut c)
        };
        // OpenSSL 3 writes a key the keychain cannot read unless asked for the old form; LibreSSL has no -legacy
        export(true).or_else(|_| export(false))?;
        let _ = std::fs::remove_file(kc);
        let security = |args: &[&std::ffi::OsStr]| run(Command::new("/usr/bin/security").args(args));
        let (pass, kc) = (std::ffi::OsStr::new(KEYCHAIN_PASS), kc.as_os_str());
        security(&["create-keychain".as_ref(), "-p".as_ref(), pass, kc])?;
        security(&["set-keychain-settings".as_ref(), kc])?;
        security(&["unlock-keychain".as_ref(), "-p".as_ref(), pass, kc])?;
        security(&["import".as_ref(), p12.as_os_str(), "-k".as_ref(), kc, "-P".as_ref(), pass, "-T".as_ref(), "/usr/bin/codesign".as_ref()])?;
        security(&["set-key-partition-list".as_ref(), "-S".as_ref(), "apple-tool:,apple:,codesign:".as_ref(), "-s".as_ref(), "-k".as_ref(), pass, kc])?;
        Ok(())
    })();
    let _ = std::fs::remove_dir_all(&tmp);
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root(name: &str) -> PathBuf {
        let r = std::env::temp_dir().join(format!("figaro-ownapp-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&r);
        std::fs::create_dir_all(&r).unwrap();
        r
    }

    fn fake_app(at: &Path, version: &str, mark: Option<&str>) {
        std::fs::create_dir_all(at.join("Contents/MacOS")).unwrap();
        std::fs::create_dir_all(at.join("Contents/Resources")).unwrap();
        std::fs::write(at.join("Contents/MacOS/figaro"), b"x").unwrap();
        std::fs::write(at.join("Contents/Info.plist"), PLIST.replace(env!("CARGO_PKG_VERSION"), version)).unwrap();
        if let Some(m) = mark {
            std::fs::write(at.join(MARK), m).unwrap();
        }
    }

    #[test]
    fn the_plist_has_this_version_and_the_reasons() {
        assert!(PLIST.contains("<key>CFBundleIdentifier</key><string>app.figaro</string>"));
        assert!(PLIST.contains("NSMicrophoneUsageDescription") && PLIST.contains("NSSpeechRecognitionUsageDescription"));
        let r = root("plist");
        fake_app(&r.join("Figaro.app"), env!("CARGO_PKG_VERSION"), None);
        assert_eq!(version_in(&r.join("Figaro.app")).as_deref(), Some(env!("CARGO_PKG_VERSION")));
        let _ = std::fs::remove_dir_all(&r);
    }

    #[test]
    fn russian_reasons_are_strings_of_every_key() {
        let s = reasons(lang::Lang::Russian);
        assert!(s.lines().count() >= 8 && s.lines().all(|l| l.starts_with("\"NS") && l.ends_with("\";")), "{s}");
        assert!(s.contains("\"NSMicrophoneUsageDescription\" = \""));
    }

    #[test]
    fn an_app_from_the_site_is_used_and_left_as_it_is() {
        let r = root("site");
        let (system, mine) = (r.join("Applications"), r.join("home/Applications"));
        fake_app(&system.join("Figaro.app"), "0.0.1", None);
        let before = std::fs::read(system.join("Figaro.app/Contents/Info.plist")).unwrap();
        let exe = r.join("figaro");
        std::fs::write(&exe, b"new").unwrap();
        assert_eq!(place(&exe, &system, &mine).unwrap(), system.join("Figaro.app"));
        assert_eq!(std::fs::read(system.join("Figaro.app/Contents/Info.plist")).unwrap(), before);
        assert!(!mine.exists(), "nothing is made beside it");
        // one the person put in their own Applications is used too
        let _ = std::fs::remove_dir_all(&system);
        fake_app(&mine.join("Figaro.app"), "0.0.1", None);
        assert_eq!(place(&exe, &system, &mine).unwrap(), mine.join("Figaro.app"));
        assert!(!made_here(&mine.join("Figaro.app")));
        let _ = std::fs::remove_dir_all(&r);
    }

    #[test]
    fn an_app_made_here_for_this_program_is_not_made_again() {
        let r = root("same");
        let exe = r.join("figaro");
        std::fs::write(&exe, b"new").unwrap();
        let mine = r.join("home/Applications");
        fake_app(&mine.join("Figaro.app"), "0.0.1", Some(&made_from(&exe).unwrap()));
        assert_eq!(place(&exe, &r.join("none"), &mine).unwrap(), mine.join("Figaro.app"));
        assert_eq!(std::fs::read(mine.join("Figaro.app/Contents/MacOS/figaro")).unwrap(), b"x");
        let _ = std::fs::remove_dir_all(&r);
    }

    #[test]
    fn another_build_of_the_program_changes_the_mark() {
        let r = root("mark");
        let exe = r.join("figaro");
        std::fs::write(&exe, b"one").unwrap();
        let a = made_from(&exe).unwrap();
        std::fs::write(&exe, b"other").unwrap();
        assert_ne!(a, made_from(&exe).unwrap());
        let _ = std::fs::remove_dir_all(&r);
    }
}
