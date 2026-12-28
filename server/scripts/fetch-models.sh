#!/usr/bin/env bash
# Download the model weights into HF_CACHE once (the list and versions: compose.yaml,
# service `fetch`). The model servers run offline.
# Usage: scripts/fetch-models.sh   (from server/, reads .env)
set -euo pipefail
cd "$(dirname "$0")/.."
docker compose --profile fetch run --rm fetch
