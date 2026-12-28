# figaro-hear

A small program that turns speech into text on the computer it runs on. Figaro starts it, hands it the sound of a phrase through standard input and reads the words from standard output. It opens no connection and keeps nothing.

**This folder has its own licence: GNU GPL, version 3 or later** ([LICENSE](LICENSE)). The rest of the repository is under the Apache License 2.0. `figaro-hear` is a separate program: nothing of this folder is compiled into `figaro`, and `figaro` works without it.

## What is here

- `src/main.rs`: the program and how it is spoken to (at the top of the file).
- `engine/`: [TinyASR](https://github.com/dkaraush/tinyasr), commit `39021c5372df3d311c9968583c60331e03ab097b`, GPL-3.0-or-later.
- `models.sh`: fetches the language models that go into the package, and checks their SHA-256.

## What was changed in the engine

Changed in December 2026 for commands of one word:

- `src/context.rs`: a hint may be a single token long ("да", "no");
- `src/file.rs`: `Transcription::whole` recognizes a recording as it is, without the voice detector, which drops a lone "no".

`Cargo.toml` is shorter; the web page, the C header and the models are left out.

## The models

`en-ru-uk` (English, Russian and Ukrainian in one file) and the voice detector `silero_vad.onnx` go into the package. The others are downloaded from <https://huggingface.co/TelegramMessenger/TinyASR> when the person chooses their language. They are published under the GPL too; Silero VAD is under the MIT licence.

## Build and check

```sh
cd hearing && cargo build --release && cargo test --release
```

`app/bundle.sh` and the release workflow for Windows build it and put it beside `figaro`.
