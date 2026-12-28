#!/bin/sh
# Type-checks the Windows build from a Mac or Linux in a minute: errors and warnings of code
# behind cfg(target_os = "windows"), and of shared code that only one system uses.
#
#   scripts/check-windows.sh
#
# Needs `rustup target add x86_64-pc-windows-msvc`. It checks, it does not link: the TLS
# library needs Windows headers, so for this check only app/Cargo.toml and crates/dictation/Cargo.toml ask
# ureq for no default features, and are put back as they were afterwards. The last check is
# with whisper.cpp, as the release has it: its Rust side alone, the C++ is not built. The
# release workflow on GitHub still builds the real thing.
set -eu
app=$(cd "$(dirname "$0")/../app" && pwd)
keep=$(mktemp -d)
dictation=$app/../crates/dictation
cp "$app/Cargo.toml" "$app/Cargo.lock" "$keep/"
cp "$dictation/Cargo.toml" "$keep/dictation.toml"
trap 'cp "$keep/Cargo.toml" "$keep/Cargo.lock" "$app/"; cp "$keep/dictation.toml" "$dictation/Cargo.toml"; rm -rf "$keep"' EXIT INT TERM
sed -e 's/^ureq = { version = "3", features = \["json"\] }/ureq = { version = "3", default-features = false, features = ["json"] }/' "$keep/Cargo.toml" > "$app/Cargo.toml"
grep -q 'default-features = false, features = \["json"\]' "$app/Cargo.toml" || { echo "The ureq line of app/Cargo.toml changed: update this script." >&2; exit 1; }
sed -e 's/^ureq = "\(.*\)"$/ureq = { version = "\1", default-features = false }/' "$keep/dictation.toml" > "$dictation/Cargo.toml"
grep -q '^ureq = .*default-features = false' "$dictation/Cargo.toml" || { echo "The ureq line of crates/dictation/Cargo.toml changed: update this script." >&2; exit 1; }
target=${CARGO_TARGET_DIR:-$app/target}/windows-check
cd "$app"
CARGO_TARGET_DIR=$target RUSTFLAGS="-D warnings" cargo check --target x86_64-pc-windows-msvc --tests
CARGO_TARGET_DIR=$target RUSTFLAGS="-D warnings" cargo check --target x86_64-pc-windows-msvc
# whisper.h asks only for FILE of the Windows headers; DOCS_RS stops its build script before the C++
mkdir "$keep/include"
echo 'typedef struct _iobuf FILE;' > "$keep/include/stdio.h"
CARGO_TARGET_DIR=$target RUSTFLAGS="-D warnings" DOCS_RS=1 BINDGEN_EXTRA_CLANG_ARGS="-ffreestanding -I$keep/include" \
  cargo check --target x86_64-pc-windows-msvc --tests --features local-whisper
echo "Windows: no errors, no warnings."
