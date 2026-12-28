# Figaro

A computer-use agent for macOS and Windows, written in Rust. Tell it what to do, by voice or from a chat with your AI agent, and it does it with your real mouse, keyboard and screen. It works with any model that can plan the steps.

## Install

- **macOS** (Apple silicon, macOS 13 or later): download the disk image from [figaro.md](https://figaro.md), open it and drag Figaro onto Applications. For the command line only: `curl -fsSL https://figaro.md/install.sh | sh`.
- **Windows** (10 or 11, x64): download the installer from [figaro.md](https://figaro.md).

Every version, with checksums, is also under [Releases](https://github.com/sinups/figaro/releases).

Figaro updates itself; the update is checked against its checksum and signature before it is put in place.

## First steps

1. Open Figaro and give it the permissions it asks for: on a Mac, Accessibility and Screen Recording.
2. Pick who plans the steps: [Claude Code](https://code.claude.com/docs) or [Codex](https://developers.openai.com/codex) with your own subscription, or a local model behind an OpenAI-compatible API.
3. Write a task in your agent's chat (the Start page gives the instructions to paste there), or hold the dictation key and say it.

## Safety

Figaro works on your real screen, so it is careful by design:

- **Esc** stops it at any moment.
- It never types into password managers, terminals or system sign-in windows, and does not answer system prompts for you.
- Before an action that cannot be undone, such as sending a message, paying or deleting for good, a second model checks that you asked for it, and Figaro asks for your yes when in doubt. In the careful mode (“How it works”, “When to ask you”) it asks every time and stays out of terminals, password managers and password fields. The check is a model too, so it can be wrong.
- Your screen goes only to the planner you chose, and to your own GPU server if you set one up. A diagnostic report leaves your computer only when you send it yourself, with keys, mail addresses and your user name taken out.

## Build from source

| | macOS | Windows |
|---|---|---|
| Needs | Rust, CMake, Xcode command line tools | Rust, CMake, Visual Studio Build Tools |
| Build and start | `scripts/dev.sh` | `.\scripts\dev.ps1` |

`cargo install figaro` builds the same program from crates.io and, on a Mac, makes a `Figaro.app` of it that keeps its permissions: see [app/README.md](app/README.md#with-cargo-install). `scripts/dev.sh` builds `app/dist/Figaro.app` and opens it; the modes `test`, `check` and `pilot` are described in [app/README.md](app/README.md). Nothing in the build or the tests touches your mouse or keyboard.

| Folder | What is inside |
|---|---|
| `app/` | The program: code, `README.md` (running it, the CLI, connecting an agent), `ARCHITECTURE.md` (how it is built), `ENGINE_V0.md` (the engine's protocol) |
| `crates/` | Libraries: the interface language (`lang`), dictation (`dictation`) and macOS permissions (`macperm`), on crates.io as `figaro-lang`, `figaro-dictation` and `figaro-macperm` |
| `scripts/` | Building, checking, translations, the changelog and releases |
| `server/` | Optional, for those with an NVIDIA GPU: livelier voices for the replies and finding a button on the screenshot. The program works without it |

The interface is in English, Russian, Spanish, French or Romanian: the system's language by default, changed in the settings.

## Versions

[CHANGELOG.md](CHANGELOG.md) says what each version brought. Up to 0.4.35 Figaro was written in a private repository, so the history of the code here starts with that version.

## Taking part

[CONTRIBUTING.md](CONTRIBUTING.md) says how to report a bug, suggest something or send code. Report a security problem in private: [SECURITY.md](SECURITY.md).

## License

Copyright 2026 The Figaro authors. Figaro is licensed under the [Apache License 2.0](LICENSE): use, change and share it, also in commercial work; keep the notices and mark the files you changed. The Figaro name and logo are not covered by the license. Unless you say otherwise, what you send to this repository comes under the same license.

One folder has a licence of its own: [hearing/](hearing/) is `figaro-hear`, a separate program that turns speech into text, under the [GNU GPL 3.0 or later](hearing/LICENSE). Figaro starts it; nothing of it is compiled into `figaro`.

The libraries it is built from are listed with their licenses in [app/THIRD_PARTY.txt](app/THIRD_PARTY.txt), and `figaro licences` prints the same. The models it can download have licenses of their own; those of the models for a server are listed in `server/models.md`.
