#!/bin/sh
# Keeps CHANGELOG.md and its Russian twin CHANGELOG.ru.md: the program, the website and the
# releases on GitHub show them.
#
#   scripts/changelog.sh               what was merged since the file was changed last: is a line missing?
#   scripts/changelog.sh 0.4.0         “Unreleased” becomes this version, with today's date, and the
#                                      version of the program and its crates becomes this one
#   scripts/changelog.sh --notes 0.4.0 the English text for the release on GitHub
#
# The website reads the file too, so keep its form: “## 0.4.0 - 2026-12-31”, a sentence,
# “### New”, “### Better”, “### Fixed”, a line for each thing. CHANGELOG.ru.md has the
# same lines in the same places, in Russian, with the headings as they are. “(Mac)” or
# “(Windows)”: works on that system only.
set -eu
cd "$(dirname "$0")/.."
file=CHANGELOG.md
notes=
[ "${1:-}" = --notes ] && { notes=1; shift; }
version="${1:-}"
version="${version#v}"
case "$version" in *[!0-9.]*) echo "usage: scripts/changelog.sh [--notes] [0.4.0]" >&2; exit 2 ;; esac

part() { # the text under “## $1”
  awk -v want="## $1" '/^## /{ on = ($0 == want || index($0, want " - ") == 1); next } on' "$file" | sed -e '/./,$!d'
}

if [ -n "$notes" ]; then
  [ -n "$version" ] || { echo "--notes needs a version" >&2; exit 2; }
  text="$(part "$version")"
  [ -n "$text" ] || text="$(part Unreleased)"
  if [ -z "$text" ]; then
    # nobody wrote a line: the titles of what was merged since the last release
    last="$(git describe --tags --abbrev=0 --exclude "v$version" 2>/dev/null || true)"
    text="$(git log --first-parent --format='- %s' ${last:+"$last..HEAD"})"
  fi
  printf '%s\n' "$text"
elif [ -n "$version" ]; then
  grep -q '^## Unreleased$' "$file" || { echo "$file has no “Unreleased” part." >&2; exit 1; }
  new="$(mktemp)"
  trap 'rm -f "$new"' EXIT
  for f in "$file" CHANGELOG.ru.md; do
    sed "s/^## Unreleased\$/## $version - $(date +%Y-%m-%d)/" "$f" > "$new"
    cat "$new" > "$f"
  done
  # the four crates go to crates.io together: one version, and each asks for the others' one
  for f in app/Cargo.toml crates/lang/Cargo.toml crates/macperm/Cargo.toml crates/dictation/Cargo.toml; do
    sed -e "1,/^version = /s/^version = \".*\"/version = \"$version\"/" \
      -e "/package = \"figaro-/s/version = \"[^\"]*\"/version = \"$version\"/" "$f" > "$new"
    cat "$new" > "$f"
  done
  echo "Version $version: build once so that the Cargo.lock files take it."
else
  git log --first-parent --format='- %s' "$(git log -1 --format=%H -- "$file")..HEAD"
fi
