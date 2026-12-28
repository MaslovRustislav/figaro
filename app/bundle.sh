#!/bin/zsh
# Builds "Figaro.app": a real macOS app, so permissions (Accessibility,
# Screen Recording, Microphone) are granted to the app itself and the app can be
# dragged straight into the lists in System Settings.
set -e
cd "$(dirname "$0")"
cargo build --release
APP="dist/Figaro.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
# where cargo just built it: with CARGO_TARGET_DIR set, target/ holds an older build
cp "${CARGO_TARGET_DIR:-target}/release/figaro" "$APP/Contents/MacOS/figaro"
# What turns speech into text at once, without a download: a separate program with a licence of
# its own (../hearing) and the models of English and Russian.
(cd ../hearing && cargo build --release --locked)
cp "${CARGO_TARGET_DIR:-../hearing/target}/release/figaro-hear" "$APP/Contents/MacOS/figaro-hear"
../hearing/models.sh dist/hearing
mkdir -p "$APP/Contents/Resources/hearing"
cp dist/hearing/*.tzf dist/hearing/*.onnx ../hearing/LICENSE ../hearing/README.md "$APP/Contents/Resources/hearing/"
# the same Info.plist as the one build.rs puts into the program; a release passes its version
# (digits and dots only, as macOS wants it), otherwise it is the one in Cargo.toml
VERSION="${FIGARO_VERSION:-$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)}"
sed "s/@VERSION@/$VERSION/g" Info.plist > "$APP/Contents/Info.plist"
# The same reasons for a system in Russian: the texts are `bundle.info_plist` in the Russian
# word list, keyed by the Info.plist key.
mkdir -p "$APP/Contents/Resources/en.lproj" "$APP/Contents/Resources/ru.lproj"
python3 - ../crates/lang/words/ru.json "$APP/Contents/Resources/ru.lproj/InfoPlist.strings" <<'PY'
import json, sys
reasons = json.load(open(sys.argv[1], encoding="utf-8"))["bundle.info_plist"]
quote = lambda s: '"' + s.replace("\\", "\\\\").replace('"', '\\"') + '"'
with open(sys.argv[2], "w", encoding="utf-8") as out:
    for key, text in reasons.items():
        out.write(f"{quote(key)} = {quote(text)};\n")
PY
# Icon: Figaro's face, drawn by the program just built (no external assets). From the copy in
# the bundle: with CARGO_TARGET_DIR set, ./target holds no program, and releases went without it.
"$APP/Contents/MacOS/figaro" --make-icon dist/icon.png
ICONSET=dist/AppIcon.iconset
rm -rf $ICONSET && mkdir -p $ICONSET
for s in 16 32 128 256 512; do
  sips -z $s $s dist/icon.png --out $ICONSET/icon_${s}x${s}.png >/dev/null
  sips -z $((s*2)) $((s*2)) dist/icon.png --out $ICONSET/icon_${s}x${s}@2x.png >/dev/null
done
iconutil -c icns $ICONSET -o "$APP/Contents/Resources/AppIcon.icns"
rm -rf $ICONSET
[[ -s "$APP/Contents/Resources/AppIcon.icns" ]] || { echo "The icon was not made." >&2; exit 1; }
# Signing. macOS ties Accessibility / Screen Recording to the app's designated
# requirement. A signature from a stable certificate keeps that requirement the
# same across rebuilds, so the toggles in System Settings keep working.
#  - FIGARO_SIGN_IDENTITY="<name or SHA-1>" signs with an identity you choose
#    (for example your Apple Development certificate); FIGARO_SIGN_KEYCHAIN names the
#    keychain it is in, if not the default one. A "Developer ID Application" identity also
#    gets the hardened runtime and a timestamp, which notarization requires;
#  - FIGARO_SIGN_IDENTITY="-" signs ad-hoc at once and creates no certificate (CI);
#  - otherwise a local self-signed certificate is created once in
#    signing/figaro.keychain-db (a separate keychain, the login keychain is not touched)
#    and reused for every build;
#  - if both fail, an ad-hoc signature with an identifier-only requirement is the fallback.
SIGN_CN="Figaro Local Signing"
KC="$PWD/signing/figaro.keychain-db"
KC_PASS="figaro-local"
make_local_identity() {
  mkdir -p signing
  local tmp; tmp=$(mktemp -d)
  cat > "$tmp/cfg" <<'CFG'
[req]
distinguished_name = dn
x509_extensions = ext
prompt = no
[dn]
CN = Figaro Local Signing
[ext]
basicConstraints = critical,CA:false
keyUsage = critical,digitalSignature
extendedKeyUsage = critical,codeSigning
CFG
  openssl req -x509 -newkey rsa:2048 -nodes -days 3650 -config "$tmp/cfg" \
    -keyout "$tmp/key.pem" -out "$tmp/cert.pem" 2>/dev/null
  openssl pkcs12 -export -legacy -inkey "$tmp/key.pem" -in "$tmp/cert.pem" -name "$SIGN_CN" \
    -out "$tmp/id.p12" -passout pass:"$KC_PASS" 2>/dev/null ||
  openssl pkcs12 -export -inkey "$tmp/key.pem" -in "$tmp/cert.pem" -name "$SIGN_CN" \
    -out "$tmp/id.p12" -passout pass:"$KC_PASS"
  rm -f "$KC"
  security create-keychain -p "$KC_PASS" "$KC"
  security set-keychain-settings "$KC"
  security unlock-keychain -p "$KC_PASS" "$KC"
  security import "$tmp/id.p12" -k "$KC" -P "$KC_PASS" -T /usr/bin/codesign >/dev/null
  security set-key-partition-list -S apple-tool:,apple:,codesign: -s -k "$KC_PASS" "$KC" >/dev/null
  security find-certificate -c "$SIGN_CN" -p "$KC" > "$tmp/trust.pem"
  security add-trusted-cert -r trustRoot -p codeSign -k "$KC" "$tmp/trust.pem"
  rm -rf "$tmp"
}
# The speech program first, under a name of its own: `--deep` would sign it as Figaro itself.
HEAR="$APP/Contents/MacOS/figaro-hear"
signed=""
if [ "$FIGARO_SIGN_IDENTITY" = "-" ]; then
  : # ad-hoc below
elif [ -n "$FIGARO_SIGN_IDENTITY" ]; then
  opts=(--force --sign "$FIGARO_SIGN_IDENTITY")
  entitled=()
  [ -n "$FIGARO_SIGN_KEYCHAIN" ] && opts+=(--keychain "$FIGARO_SIGN_KEYCHAIN")
  if [[ "$FIGARO_SIGN_IDENTITY" == "Developer ID Application"* ]]; then
    # the hardened runtime blocks the microphone and Apple Events without these
    cat > dist/entitlements.plist <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>com.apple.security.device.audio-input</key><true/>
  <key>com.apple.security.automation.apple-events</key><true/>
</dict>
</plist>
PLIST
    opts+=(--options runtime --timestamp)
    entitled=(--entitlements dist/entitlements.plist)
  fi
  # an identity was asked for: without it the build fails instead of signing differently
  codesign "${opts[@]}" --identifier app.figaro.hear "$HEAR"
  codesign "${opts[@]}" "${entitled[@]}" --identifier app.figaro "$APP"
  signed="identity"
else
  [ -f "$KC" ] && ! security find-identity -v -p codesigning "$KC" 2>/dev/null | grep -q "$SIGN_CN" && rm -f "$KC"
  [ -f "$KC" ] || make_local_identity || true
  if [ -f "$KC" ]; then
    security unlock-keychain -p "$KC_PASS" "$KC" 2>/dev/null || true
    eval "saved=($(security list-keychains -d user))"
    security list-keychains -d user -s "$KC" "${saved[@]}"
    codesign --force --keychain "$KC" --sign "$SIGN_CN" --identifier app.figaro.hear "$HEAR" &&
      codesign --force --keychain "$KC" --sign "$SIGN_CN" --identifier app.figaro "$APP" && signed="local certificate"
    security list-keychains -d user -s "${saved[@]}"
  fi
fi
if [ -z "$signed" ]; then
  codesign --force --sign - --identifier app.figaro.hear "$HEAR"
  codesign --force --sign - --identifier app.figaro \
    --requirements '=designated => identifier "app.figaro"' "$APP"
  signed="ad-hoc"
fi
echo "Signature: $signed"
codesign -d -r- "$APP" 2>&1 | grep designated || true
echo "Done: $APP"
