#!/bin/zsh
# Builds a release: the Mac program here (or on GitHub, for the release workflow), signed with a Developer ID certificate from the
# keychain and checked by Apple; the Windows one on GitHub Actions (release.yml), started at
# the beginning and waited for at the end, so the two are built at the same time.
#
#   FIGARO_SIGN_IDENTITY="Developer ID Application: …" NOTARY_KEY=file.p8 \
#   NOTARY_KEY_ID=… NOTARY_ISSUER_ID=… scripts/release-mac.sh 0.4.0 [--to-folder DIR]
#
# --to-folder DIR lays both archives out for the site, with SHA256SUMS.txt and latest.json,
# which the installed copies read at https://figaro.md/update/. The site serves the folder as
# dist/update. Nothing here publishes. Run it on the commit of the release, pushed to main.
# FIGARO_NO_WINDOWS=1 leaves Windows out.
# Keep to one team: an installed copy takes
# only an update signed by the same one.
set -euo pipefail
version="${1:-}"
[[ "$version" =~ '^[0-9]+\.[0-9]+\.[0-9]+$' && ( $# == 1 || ( $# == 3 && "$2" == --to-folder ) ) ]] \
  || { echo "usage: scripts/release-mac.sh 0.4.0 [--to-folder DIR]" >&2; exit 2; }
folder=""
[[ "${2:-}" == --to-folder ]] && folder="${3:A}"
: "${FIGARO_SIGN_IDENTITY:?}" "${NOTARY_KEY:?}" "${NOTARY_KEY_ID:?}" "${NOTARY_ISSUER_ID:?}"
[[ "$FIGARO_SIGN_IDENTITY" == "Developer ID Application"* ]] || { echo "Apple checks only what a Developer ID certificate signed." >&2; exit 1; }
[[ -f "$NOTARY_KEY" ]] || { echo "No such file: $NOTARY_KEY" >&2; exit 1; }
cd "${0:A:h}/../app"
# the program and its three crates go to crates.io together, with the release's version
for toml in Cargo.toml ../crates/{lang,macperm,dictation}/Cargo.toml; do
  [[ "$(sed -n 's/^version = "\(.*\)"/\1/p' "$toml" | head -1)" == "$version" ]] || { echo "$toml does not say version $version: scripts/changelog.sh $version sets it" >&2; exit 1; }
done
app="dist/Figaro.app"
[[ "$(uname -m)" == arm64 ]] && arch=arm64 || arch=x64
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

# GitHub over a network that drops for a moment: a call is tried again before the release stops
again() {
  local n
  for n in 1 2 3 4 5; do
    "$@" && return 0
    sleep $((n * 5))
  done
  return 1
}

# Waits for the Windows run to end; true when it succeeded. A question GitHub does not answer
# is asked again in 20 s, for 10 minutes in a row at most.
windows_built() {
  local state fails=0
  while true; do
    if state="$(gh run view "$1" --json status,conclusion -q '.status + " " + .conclusion' 2>/dev/null)"; then
      fails=0
      if [[ "$state" == completed* ]]; then
        [[ "$state" == "completed success" ]]
        return
      fi
    elif (( ++fails >= 30 )); then
      echo "GitHub has not answered for 10 minutes." >&2
      return 1
    fi
    sleep 20
  done
}

# A download cut short leaves files behind, and the next one stops at them: each try starts clean.
windows_files() {
  rm -rf "$work/windows"
  gh run download "$1" -n windows-x64 -D "$work/windows"
}

# Windows: built on GitHub from main, which has to be this very commit
windows=""
if [[ -n "$folder" && -z "${FIGARO_NO_WINDOWS:-}" ]]; then
  [[ -z "$(git status --porcelain)" ]] || { echo "There are changes nobody committed." >&2; exit 1; }
  git fetch -q origin main
  [[ "$(git rev-parse HEAD)" == "$(git rev-parse origin/main)" ]] || { echo "Run it on main as it is on GitHub: the Windows program is built from there." >&2; exit 1; }
  since="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
  again gh workflow run release.yml --ref main -f version="$version"
  for _ in {1..30}; do
    windows="$(gh run list --workflow release.yml --event workflow_dispatch --commit "$(git rev-parse HEAD)" --created ">=$since" --json databaseId -q '.[0].databaseId' 2>/dev/null || true)"
    [[ -n "$windows" ]] && break
    sleep 2
  done
  [[ -n "$windows" ]] || { echo "The Windows run did not show up on GitHub." >&2; exit 1; }
  echo "Windows is being built on GitHub: run $windows"
fi

FIGARO_VERSION="$version" ./bundle.sh
# the libraries ask for their licences to go along; the build above fetched the last of them
../scripts/licences.py --check
codesign --verify --deep --strict "$app"

ditto -c -k --keepParent "$app" "$work/Figaro.zip"
xcrun notarytool submit "$work/Figaro.zip" --wait --timeout 30m \
  --key "$NOTARY_KEY" --key-id "$NOTARY_KEY_ID" --issuer "$NOTARY_ISSUER_ID" | tee "$work/answer"
grep -q "status: Accepted" "$work/answer" || { echo "Apple did not accept it: xcrun notarytool log <id> tells why." >&2; exit 1; }
xcrun stapler staple "$app"
spctl -a -t exec -vv "$app"

name="Figaro-$version-macos-$arch.zip"
rm -f "dist/$name"
ditto -c -k --keepParent "$app" "dist/$name"
sum="$(shasum -a 256 "dist/$name" | cut -d' ' -f1)"
echo "$sum  app/dist/$name"

# For the site: a disk image that opens on Figaro and the Applications folder, to drag one onto
# the other. The zip stays: the installed copies update from it.
[[ -s "$app/Contents/Resources/AppIcon.icns" ]] || { echo "The program has no icon." >&2; exit 1; }
dmg="Figaro-$version-macos-$arch.dmg"
mkdir -p "$work/dmg"
ditto "$app" "$work/dmg/Figaro.app"
ln -s /Applications "$work/dmg/Applications"
rm -f "dist/$dmg"
hdiutil create -volname "Figaro" -srcfolder "$work/dmg" -fs HFS+ -format UDZO -ov "dist/$dmg" >/dev/null
codesign --sign "$FIGARO_SIGN_IDENTITY" --timestamp "dist/$dmg"
xcrun notarytool submit "dist/$dmg" --wait --timeout 30m \
  --key "$NOTARY_KEY" --key-id "$NOTARY_KEY_ID" --issuer "$NOTARY_ISSUER_ID" | tee "$work/answer-dmg"
grep -q "status: Accepted" "$work/answer-dmg" || { echo "Apple did not accept the disk image: xcrun notarytool log <id> tells why." >&2; exit 1; }
xcrun stapler staple "dist/$dmg"
spctl -a -t open --context context:primary-signature -vv "dist/$dmg"

[[ -n "$folder" ]] || exit 0
mkdir -p "$folder"
cp "dist/$name" "dist/$dmg" "$folder/"
if [[ -n "$windows" ]]; then
  windows_built "$windows" || { echo "The Windows build failed: gh run view $windows --log-failed" >&2; exit 1; }
  again windows_files "$windows" || { echo "The Windows files did not come: gh run download $windows -n windows-x64" >&2; exit 1; }
  [[ -f "$work/windows/Figaro-$version-windows-x64.zip" ]] || { echo "No Figaro-$version-windows-x64.zip in the Windows run." >&2; exit 1; }
  cp "$work/windows/Figaro-$version-windows-x64.zip" "$folder/"
  # the installer, when the run made one
  if [[ -f "$work/windows/Figaro-$version-windows-x64-setup.exe" ]]; then
    cp "$work/windows/Figaro-$version-windows-x64-setup.exe" "$folder/"
  else
    echo "No Windows installer in this run: only the zip goes out." >&2
  fi
fi
# an older version's archives go; the sums and the list are of this version's
find "$folder" \( -name 'Figaro-*.zip' -o -name 'Figaro-*.dmg' -o -name 'Figaro-*-setup.exe' \) ! -name "Figaro-$version-*" -delete
(cd "$folder" && shasum -a 256 Figaro-"$version"-*.zip Figaro-"$version"-*.dmg $(ls Figaro-"$version"-*-setup.exe 2>/dev/null) > SHA256SUMS.txt && cat SHA256SUMS.txt)
files="$(cut -d' ' -f3 "$folder/SHA256SUMS.txt" | sed 's/.*/"&"/' | paste -sd, -)"
printf '{"version":"%s","page":"https://figaro.md/changelog/","files":[%s]}\n' "$version" "$files" > "$folder/latest.json"
echo "Laid out in $folder for the site. The owner publishes it."
