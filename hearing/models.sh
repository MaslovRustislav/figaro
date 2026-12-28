#!/bin/sh
# Lays the models of the package in the folder given: English and Russian, and the voice detector.
#
#   hearing/models.sh FOLDER
#
# What is there already and whole stays. FIGARO_HEARING_CACHE: a folder with the .gz files,
# looked into before the network.
set -eu
to=${1:?"usage: hearing/models.sh FOLDER"}
from=https://huggingface.co/TelegramMessenger/TinyASR/resolve/7a22af6ecb5b28aab96afb92be6b528b079a4d7d/models
mkdir -p "$to"
sum() { if command -v shasum >/dev/null; then shasum -a 256 "$1"; else sha256sum "$1"; fi | sed 's/^\\//' | cut -d' ' -f1; }
bring() { # its name there, its name here, the SHA-256 of the unpacked file
  if [ -f "$to/$2" ] && [ "$(sum "$to/$2")" = "$3" ]; then return; fi
  part="$to/$2.part"
  if [ -f "${FIGARO_HEARING_CACHE:-/nonexistent}/$1.gz" ]; then
    gzip -dc "$FIGARO_HEARING_CACHE/$1.gz" > "$part"
  else
    curl -fsSL --retry 5 -o "$part.gz" "$from/$1.gz"
    gzip -dc "$part.gz" > "$part"
    rm -f "$part.gz"
  fi
  if [ "$(sum "$part")" != "$3" ]; then rm -f "$part"; echo "$1 came damaged." >&2; exit 1; fi
  mv "$part" "$to/$2"
}
bring en-ru-uk.tzf tinyasr-en-ru-uk.tzf 78ab8bfdf294829dcc804ec9403283bb9ce4e69483ea59812c49ea5934b7ee69
bring silero_vad.onnx silero-vad.onnx f6f4407b41e05e277e7f5cfd9b9ae957b1dfe763c6076a934734c0b448e09b31
