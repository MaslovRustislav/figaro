//! What the program takes in when it is built, wherever it is built: in this repository or from
//! the crate on crates.io, which holds only the `app` folder.
use std::path::{Path, PathBuf};

fn main() {
    let here = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    changes(&here, &out);
    info_plist(&here, &out);
    clang_runtime();
}

/// The changelogs live at the root of the repository; `app/CHANGELOG*.md` are links to them,
/// which `cargo package` turns into copies. A checkout without links (Windows) holds only the
/// link's text there: then the file at the root is read.
fn changes(here: &Path, out: &Path) {
    for name in ["CHANGELOG.md", "CHANGELOG.ru.md"] {
        let own = here.join(name);
        let text = std::fs::read_to_string(&own).ok().filter(|t| t.starts_with("# "));
        let from = if text.is_some() { own } else { here.join("..").join(name) };
        println!("cargo:rerun-if-changed={}", from.display());
        let text = text.unwrap_or_else(|| std::fs::read_to_string(&from).unwrap_or_else(|e| panic!("{}: {e}", from.display())));
        std::fs::write(out.join(name), text).unwrap();
    }
}

/// Figaro.app's Info.plist with this version, also put into the program itself on macOS. A
/// program started outside an app (`cargo install` leaves one in ~/.cargo/bin) then still has
/// the reasons macOS shows when it asks for the microphone; without them macOS ends it.
fn info_plist(here: &Path, out: &Path) {
    let from = here.join("Info.plist");
    println!("cargo:rerun-if-changed={}", from.display());
    let version = std::env::var("CARGO_PKG_VERSION").unwrap();
    let plist = std::fs::read_to_string(&from).unwrap().replace("@VERSION@", &version);
    let to = out.join("Info.plist");
    std::fs::write(&to, plist).unwrap();
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rustc-link-arg-bins=-Wl,-sectcreate,__TEXT,__info_plist,{}", to.display());
    }
}

/// whisper.cpp's Metal code asks the macOS version with `@available`, which lives in
/// clang's runtime library. Rust links with `-nodefaultlibs`, so the library is named here.
fn clang_runtime() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }
    let dir = std::process::Command::new("xcrun").args(["clang", "--print-runtime-dir"]).output().ok();
    if let Some(out) = dir.filter(|o| o.status.success()) {
        let dir = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if std::path::Path::new(&dir).join("libclang_rt.osx.a").exists() {
            println!("cargo:rustc-link-search=native={}", dir);
            println!("cargo:rustc-link-lib=static=clang_rt.osx");
        }
    }
}
