#!/usr/bin/env bash
# Starts (or restarts) the release binary in the background; pid in .cache/server.pid.
set -euo pipefail
cd "$(dirname "$0")/.."
[ -f .cache/server.pid ] && kill "$(cat .cache/server.pid)" 2>/dev/null && sleep 0.5 || true
BIN=${BIN:-target/release/vienna-vrp}
setsid "$BIN" > .cache/server.log 2>&1 &
echo $! > .cache/server.pid
for _ in $(seq 1 50); do
  curl -sf http://127.0.0.1:8080/api/v1/health >/dev/null && { echo "server up (pid $(cat .cache/server.pid))"; exit 0; }
  sleep 0.2
done
echo "server did not start"; cat .cache/server.log; exit 1
