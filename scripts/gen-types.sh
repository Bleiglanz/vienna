#!/usr/bin/env bash
# Regenerates frontend/src/types/generated from the Rust types (ts-rs).
set -euo pipefail
cd "$(dirname "$0")/.."
out=frontend/src/types/generated
rm -rf "$out"; mkdir -p "$out"
TS_RS_EXPORT_DIR="$PWD/$out" cargo test --workspace -q export_bindings >/dev/null
# index file re-exporting every type
( cd "$out" && for f in $(ls *.ts 2>/dev/null | grep -v '^index.ts$' | sort); do n="${f%.ts}"; echo "export type { $n } from './$n'"; done ) > "$out/index.ts"
