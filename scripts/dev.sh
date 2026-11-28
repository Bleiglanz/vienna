#!/usr/bin/env bash
# Dev mode: database (compose or user-level), server on :8080, Vite on :5173.
set -euo pipefail
cd "$(dirname "$0")/.."
if command -v docker >/dev/null 2>&1 && docker compose version >/dev/null 2>&1; then
  docker compose up -d db
  export DATABASE_URL=${DATABASE_URL:-postgres://vienna:vienna@127.0.0.1:54329/vienna}
elif [ -x scripts/pg.sh ] && scripts/pg.sh start >/dev/null 2>&1; then
  export DATABASE_URL=${DATABASE_URL:-postgres://vienna:vienna@127.0.0.1:54329/vienna}
else
  echo "no PostgreSQL available: memory store"
fi
cargo run --release -p vienna-server --bin vienna-vrp &
SERVER=$!
trap 'kill $SERVER 2>/dev/null' EXIT
(cd frontend && npm run dev)
