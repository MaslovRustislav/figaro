# Contributing to Figaro

Bug reports, ideas and code are welcome. Write in English, or in Russian if that is easier in an issue.

## A bug or an idea

Open an [issue](../../issues/new/choose) and pick a template. Look through the open ones first.

- What Figaro saw and did is often private. Read a log or a debug page before you attach it, and cut out names, messages, addresses and keys. `brain.json` holds your server's token: never attach it.
- A way to get past a question, a forbidden app or the stop key is a security matter: see [SECURITY.md](SECURITY.md), not a public issue.

## Code

For anything bigger than a small fix, open an issue first, so that nobody writes what will not be taken.

1. Fork the repository, clone it and turn the hooks on: `git config core.hooksPath scripts/hooks`.
2. You need Rust and CMake, and on a Mac also Xcode's command line tools.
3. Make a branch from `main`: `feat/…`, `fix/…`, `docs/…` or `refactor/…`.
4. Build and start: `scripts/dev.sh` on a Mac, `.\scripts\dev.ps1` on Windows.
5. Check: `scripts/dev.sh check` (a warning is an error), `scripts/dev.sh test` (unit tests and the engine's self-checks) and, on a Mac, `scripts/check-windows.sh` (the Windows build, type-checked). None touches your mouse or keyboard.
6. Open a pull request against `main`, from a branch made from `main`. One idea in each, small enough to be merged within days; merge `main` into it when it moves on and solve the conflicts yourself. A maintainer merges it once the checks pass.

What a change has to keep:

- It builds on macOS and Windows. Code for one system goes behind `cfg(target_os)`. If you could check only one, say which.
- Text the person reads is written in English through `tr!("English")` or `trf!("English {}", x)`. Its translations are tables keyed by the English text, `crates/lang/tr/{ru,es,fr,ro}.json`: run `scripts/tr-strings.py --update` to add your new texts to them, and translate the languages you know. A missing translation is shown in English, and `scripts/tr-strings.py --check` lists what is left.
- What a person says, and names other programs show, are word lists in `crates/lang/words/{en,ru,es,fr,ro}.json`, read with `lang::words("module.key")`; the code holds no Russian or other words. Comments, test fixtures and examples are in English and use made-up names, not other products.
- If the person notices the change, `CHANGELOG.md` gets a line under “Unreleased”, and `CHANGELOG.ru.md` the same line in Russian at the same place (leave it in English if you do not speak Russian; a maintainer translates it).
- If behaviour, a command or the protocol changes, the document in `app/` changes with it.
- A new or updated library goes into the list of licences: `scripts/licences.py` writes it (it needs `cargo install cargo-about`).
- Nothing is tied to one computer: no paths of your own, no address of anyone's server, no keys.
- Commit messages are in English, in the imperative, and say why. They credit no AI tool; the hook refuses such lines. You answer for what you send, whatever you wrote it with.

If you work with a coding agent, it should read [CLAUDE.md](CLAUDE.md) (also linked from `AGENTS.md`): the same rules, written for it.

How the program is built: [app/ARCHITECTURE.md](app/ARCHITECTURE.md). What the engine promises: [app/ENGINE_V0.md](app/ENGINE_V0.md).

## Licence

What you send comes under the [Apache License 2.0](LICENSE), like the rest; what you send for `hearing/` comes under its [GNU GPL 3.0 or later](hearing/LICENSE). Send only what you have the right to give.
