---
name: review
description: Use after any code or documentation change in this repository, before saying the work is done, before committing and before opening a PR. Runs the build, tests and engine self-checks, and checks that docs, .gitignore and machine-independence are in order. Use also when asked to "check it", "is it ready?" or "can it be merged?", in any language.
---
# The check before "done"

Work counts as done only when everything below has passed. If something was not checked, say so plainly.

## Hard rules
1. Report only what actually ran, and include the output when something fails.
2. Do not weaken the checks to get a green result: do not remove tests or silence warnings with `#[allow]` without a reason.
3. Do not click on the real screen unless you were asked to. For checks there are `dry_run`, the synthetic desktop and PNG snapshots.

## Steps
1. Run `cd app && cargo build --release 2>&1 | grep -E "^(warning|error)"`. The output must be empty.
2. Run `cd app && cargo test --release`. All tests must pass. Then `scripts/check-windows.sh`: the Windows build, type-checked here, with no errors and no warnings.
3. If `app/src/engine/`, `exec.rs` or `desktop.rs` changed, run `figaro --engine-selftest` from your target folder (it may not be `app/target`, if `CARGO_TARGET_DIR` is set). Expect nothing to fail.
4. If the window or the agent's cursor changed: `--window-snapshot /tmp/w.png [home|tasks|providers|voice|work|access|updates|about|guide-hello|…] [dark]` (all the names are in `app/README.md`) and `--overlay-snapshot /tmp/o.png` (for the ear, `--overlay-snapshot /tmp/e.png ear`). Open the PNG and look.
5. Look for ties to one machine: `git diff main --name-only | xargs grep -nE "/Users/|[A-Z]:\\\\Users" 2>/dev/null`. The output must be empty.
6. Check that nothing extra is staged: `git status --short` shows no `.png`, logs or `target/`. Allow a new file type in `.gitignore` first, if it is really needed.
7. If behaviour, a CLI command or the protocol changed, update `app/README.md`, `app/ARCHITECTURE.md` or `app/ENGINE_V0.md` in the same PR. Every command and path in the documents must exist.
8. If text the person reads changed, run `scripts/tr-strings.py --check`; it must pass.
9. If the person notices the change, add a line to `CHANGELOG.md` under “Unreleased” (New, Better or Fixed), in plain words, and its Russian at the same place in `CHANGELOG.ru.md`. No PR numbers and no internal names. The website and the program show these files.
10. Windows: if code for it changed and you are on a Mac, run the release workflow on the branch (see `git-flow`), or say that Windows was not built.

## When you're done
If a commit or a PR comes next, call `git-flow`.
