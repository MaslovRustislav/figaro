#!/usr/bin/env bash
# Start or update everything. PROXY: traefik (a Traefik already on the server,
# e.g. Coolify), caddy (a bare server) or none (only 127.0.0.1, for SSH tunnels).
# Usage: scripts/deploy.sh [traefik|caddy|none]
set -euo pipefail
cd "$(dirname "$0")/.."
[ -f .env ] || { echo "No .env: copy .env.example to .env and fill it in." >&2; exit 1; }
set -a; . ./.env; set +a
PROXY="${1:-none}"
FILES=(-f compose.yaml)
case "$PROXY" in
  traefik) FILES+=(-f compose.traefik.yaml); LIST=compose.yaml:compose.traefik.yaml ;;
  caddy) FILES+=(-f compose.caddy.yaml); LIST=compose.yaml:compose.caddy.yaml ;;
  none) LIST=compose.yaml ;;
  *) echo "proxy: traefik, caddy or none" >&2; exit 1 ;;
esac
# remembered in .env (COMPOSE_FILE), so that a later plain `docker compose up`
# keeps the proxy: without it the gateway drops out of Traefik's routes
grep -v '^COMPOSE_FILE=' .env > .env.tmp || true
echo "COMPOSE_FILE=$LIST" >> .env.tmp && mv .env.tmp .env
scripts/fetch-models.sh
docker compose "${FILES[@]}" up -d --build
echo "Waiting for the models (the first start takes a few minutes)…"
for _ in $(seq 1 120); do
  h=$(curl -fsS "http://127.0.0.1:${GATEWAY_LOCAL_PORT:-18080}/health" || true)
  case "$h" in *'"holo":true'*'"whisper":true'*) echo "$h"; break ;; esac
  sleep 10
done
echo "Tokens: docker compose ${FILES[*]} exec gateway gateway token add <computer-name>"
