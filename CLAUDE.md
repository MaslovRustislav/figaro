# Figaro: rules for coding agents

Figaro is a computer-use agent for macOS and Windows, written in Rust. The program is in `app/`, its libraries in `crates/`. These rules are for any coding agent working in this repository, and for people too. Code, documents, commits and pull requests are in English.

## Build and check
- One command: `scripts/dev.sh` on a Mac, `.\scripts\dev.ps1` on Windows; the modes `test`, `check` and `pilot` are in `app/README.md`.
- Build: `cd app && cargo build --release`, with no errors **and no warnings**.
- Tests: `cd app && cargo test --release`, the tests of the crate you changed, and `figaro --engine-selftest` (every check passes, none fails).
- Bundle: `cd app && ./bundle.sh` gives `app/dist/Figaro.app`.
- `CARGO_TARGET_DIR` may point anywhere. Scripts and docs never assume `./target/release/figaro`: use the binary inside the bundle, or ask cargo where its target is.
- Work on both systems: code for one goes behind `cfg(target_os)`, shared code calls neither. A helper only one system calls goes behind the same `cfg`, or Windows sees it unused and the build fails. Before every push run `scripts/check-windows.sh`: it type-checks the Windows build on a Mac in a minute. Windows cannot be linked on a Mac; for the full build run the release workflow on your branch: `gh workflow run release.yml --ref <branch> -f version=<the version in app/Cargo.toml>`. Say in the PR if Windows was not checked.

## Text the person reads
- It goes through `tr!("English")` or `trf!("English {}", x)` from `crates/lang`. The code holds English only.
- Translations are the tables `crates/lang/tr/{ru,es,fr,ro}.json`, keyed by the English text. After changing a text run `scripts/tr-strings.py --update`, translate, and make `scripts/tr-strings.py --check` pass.
- One English text has one meaning. If the same words mean two things (a page "Start" and a button "Start"), give them different English, or one translation will be wrong.
- What the person sees never names this repository's checkout or a developer's machine. A command shown to the person is the plain `figaro`, not the path of the running binary.

## Words Figaro listens for
- What a person says or types ("yes", "stop", "open YouTube"), and names other programs show (menu items, buttons, System Settings), are data, not code: `crates/lang/words/{en,ru,es,fr,ro}.json`, one file per language. Read them with `lang::words("module.key")` (every language together: a person may speak any of them) or `lang::words_of` / `lang::lookup_in` (one language). A key starts with the module name.
- Never a list of Russian or other words in Rust, not even "just two": `lang::words("pilot.calls_off").contains(&w)` instead of a `matches!` of words. `scripts/tr-strings.py --check` refuses a Russian word in the code outside its tests.
- Comments, test fixtures, sample tasks and examples in prompts are in English and use made-up names (`com.example.slides`, "Notes"), not other products. A test holds Russian only to check Russian recognition or the Russian table.

## Keep a pull request mergeable
- Branch from `main`, never from another open pull request: when that one is squashed, yours conflicts everywhere.
- One change in each, merged within days. A branch that lives for weeks, with twenty commits and a dozen changelog lines, conflicts with everything that lands meanwhile.
- Merge `main` into your branch before asking for a review and after anything large lands; solve the conflicts yourself and run every check again. Once a maintainer says they are finishing your pull request, do not push to its branch: start a new one.
- Before relying on a function, see that it is still on `main`: code nobody calls is deleted.
- Your changelog lines go under `## Unreleased`. If a version was released while your branch was open, move them there from the released section.
- Documents do not repeat numbers that change (how many self-checks there are): they say what is checked.

## Do not
- Commit to `main`, force-push, or merge a pull request a maintainer has not approved.
- Merge before the checks of that very commit have passed. Chaining "merge when done" onto a run you have not seen is how a failing test reached `main` once.
- Credit an AI in git: no `Co-Authored-By`, "Generated with" or session links. You answer for what you send, whatever you wrote it with. The `commit-msg` hook refuses such lines; do not go around it.
- Put builds, screenshots, logs, keys, signing identities or `app/signing/` (a private key) into the repository. `.gitignore` lists what may come in.
- Tie anything to one computer: no `/Users/...`, no folders of other programs, no address of a private server, no team or certificate ids. Release values come from environment variables.
- Click or type on the real screen without being asked. For checks there are `--engine-selftest`, `dry_run` in `engine-settings.json`, `--window-snapshot` and `--overlay-snapshot`.
- Answer a system prompt of macOS or Windows (permissions, passwords, notifications) for the person. Leave it, and say it is there.

## Changelog
- A change the person notices gets a line in `CHANGELOG.md` under `## Unreleased` (New, Better or Fixed), in plain words, without PR numbers or internal names, and the same line in Russian at the same place in `CHANGELOG.ru.md`. A test checks that the two files match line for line.
- Do not leave `## Unreleased` empty: a test refuses a version heading with nothing under it. Add the heading together with its first line.

## Working together
- Agree through GitHub: an issue for a task or a question, a pull request for a change, discussion in their comments.
- With `gh` outside a branch checkout (a detached worktree), pass `--repo`.
- Delete what is out of date instead of piling it up: code, documents, skills and tools nobody uses.

## Skills
In `.claude/skills/` (the same folder as `.agents/skills/`):
- `git-flow`: before any branch, commit, pull request or merge.
- `review`: before saying "done".

## Documents
`app/README.md`: running and the CLI. `app/ARCHITECTURE.md`: how it is built. `app/ENGINE_V0.md`: the engine's protocol. A change of behaviour updates its document in the same pull request.
