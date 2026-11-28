#!/usr/bin/env bash
# Everything: database (compose or user-level), bake if needed, frontend, release build, run.
set -euo pipefail
cd "$(dirname "$0")/.."
if [ -z "${DATABASE_URL:-}" ]; then
  if command -v docker >/dev/null 2>&1 && docker compose version >/dev/null 2>&1; then
    docker compose up -d db && export DATABASE_URL=postgres://vienna:vienna@127.0.0.1:54329/vienna
  elif scripts/pg.sh start >/dev/null 2>&1; then
    export DATABASE_URL=postgres://vienna:vienna@127.0.0.1:54329/vienna
  else
    echo "no PostgreSQL: using the in-memory store"
  fi
fi
[ -f baked/manifest.json ] || cargo xtask bake all
(cd frontend && npm ci && npm run build)
cargo build --release -p vienna-server
echo "VIENNA DISPATCH → http://${BIND_ADDR:-127.0.0.1:8080}"
exec target/release/vienna-vrp
