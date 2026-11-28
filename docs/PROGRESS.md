# Progress

## S0 — Preflight and skeleton

Tools: rustc 1.100.0 (0ef1bc386 2026-11-09) · cargo 1.100.0 (3acc79c0c 2026-11-05) · node v24.14.1 · npm 11.11.0 · git version 2.43.0 · docker: not installed · postgres binaries: 14 16 18 19 

Hosts (HTTP HEAD): crates.io 403 (HEAD rejected; cargo works) · registry.npmjs.org 200 · download.geofabrik.de 200 · build.protomaps.com 404 on / (root only) · github.com 200 · data.wien.gv.at 302 · download.bbbike.org 200.

Reference clone: .cache/ref/vrp at v1.25.0.
Exit: scripts/check.sh PASS on skeleton.

## S1 — Domain model, evaluator, constraints

`cargo test -p vrp-domain`: 61 tests (eval 21, plan/edit 18, shift 13, solve 7, property 2) + 33 ts-rs export tests — all pass. `scripts/check.sh` PASS. 33 TS types generated.
