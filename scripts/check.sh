#!/usr/bin/env bash
# Full local verification: stops at the first failure.
set -euo pipefail
cd "$(dirname "$0")/.."
echo "== fmt";     cargo fmt --all -- --check
echo "== clippy";  cargo clippy --workspace --all-targets -- -D warnings
echo "== test";    cargo test --workspace -q
echo "== types";   scripts/gen-types.sh && git diff --exit-code -- frontend/src/types/generated
echo "== frontend"
(cd frontend && npm run -s typecheck && npm run -s test && npm run -s lint:strings && npm run -s build)
echo "== check.sh OK"
