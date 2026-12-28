#!/bin/sh
# Figaro on macOS, one command — like `npm run dev`.
#
#   scripts/dev.sh            build, bundle (signed, so permissions stay) and open the app
#   scripts/dev.sh test       unit tests and the engine self-checks
#   scripts/dev.sh check      compile only, warnings are errors
#   scripts/dev.sh pilot      voice pilot (hold the dictation key, speak)
#   scripts/dev.sh -- ARGS    run the bundled program with ARGS, e.g. -- engine status
set -e
cd "$(dirname "$0")/../app"
bin="dist/Figaro.app/Contents/MacOS/figaro"
mode="${1:-run}"
[ $# -gt 0 ] && shift
case "$mode" in
  check) RUSTFLAGS="-D warnings" cargo build --release ;;
  test)
    cargo test --release
    (cd ../hearing && cargo test --release)
    cargo build --release
    ./target/release/figaro --engine-selftest ;;
  pilot) ./bundle.sh && exec "$bin" pilot "$@" ;;
  run) ./bundle.sh && open "dist/Figaro.app" ;;
  --) ./bundle.sh && exec "$bin" "$@" ;;
  *) echo "Unknown mode '$mode'. Use: run, test, check, pilot, or -- ARGS."; exit 2 ;;
esac
