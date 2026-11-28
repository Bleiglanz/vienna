#!/usr/bin/env bash
# Builds the UI and the release binary, (re)starts the server, runs Playwright specs.
# Usage: scripts/e2e.sh [spec ...]
set -euo pipefail
cd "$(dirname "$0")/.."
(cd frontend && npm run -s build >/dev/null)
cargo build --release -p vienna-server 2>&1 | tail -1
scripts/serve-bg.sh
cd frontend
npx playwright test "$@"
