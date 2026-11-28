# Progress

## S0 — Preflight and skeleton

Tools: rustc 1.100.0 (0ef1bc386 2026-11-09) · cargo 1.100.0 (3acc79c0c 2026-11-05) · node v24.14.1 · npm 11.11.0 · git version 2.43.0 · docker: not installed · postgres binaries: 14 16 18 19 

Hosts (HTTP HEAD): crates.io 403 (HEAD rejected; cargo works) · registry.npmjs.org 200 · download.geofabrik.de 200 · build.protomaps.com 404 on / (root only) · github.com 200 · data.wien.gv.at 302 · download.bbbike.org 200.

Reference clone: .cache/ref/vrp at v1.25.0.
Exit: scripts/check.sh PASS on skeleton.

## S1 — Domain model, evaluator, constraints

`cargo test -p vrp-domain`: 61 tests (eval 21, plan/edit 18, shift 13, solve 7, property 2) + 33 ts-rs export tests — all pass. `scripts/check.sh` PASS. 33 TS types generated.

## S2 — Routing graph bake and router

`cargo xtask bake routing` (Geofabrik Austria, Last-Modified 2026-11-28 01:51 UTC, 817 MB): parse 5.8 s, 4.30 M in-bbox nodes, 156 915 vertices, 167 322 segments. Truck 236 426 edges / SCC 142 791; van 254 132 edges / SCC 151 717. CH preparation ~1 s per profile. File 8.4 MB. Bake 13 s, peak RSS 0.8 GB. Load 0.12–0.13 s. Mean query 0.04–0.06 ms. 10×10 matrix (both profiles) 22 ms.
Stephansplatz → Seestadt: van 14.7 km / 26 min, truck 16.0 km / 25 min.
`cargo test -p vienna-routing`: 7 tests pass, ChRouter tests NOT skipped (districts test skipped until S3).
Vertex count is near the low end of the expected 150–400 k: every OSM node on a kept way is a vertex, but only ~157 k nodes lie on drivable ways inside the bbox.

## S3 — Basemap bake

`cargo xtask bake tiles`: pmtiles CLI v1.31.2, build 20261128, `extract --bbox=16.17,48.10,16.59,48.33 --maxzoom=15` → `vienna.pmtiles` 39.2 MB (PMTiles v3, `pmtiles show` OK). Sprites `dark*` (4 files). Fontstacks from the generated style: Noto Sans Regular / Medium / Italic → glyphs 11.1 MB (all ranges kept, < 25 MB). 21 s.
`cargo xtask bake districts`: WFS `ogdwien:BEZIRKSGRENZEOGD` (layer name verified via GetCapabilities), 23 features, simplified to 5 m, 6 decimals → 71 kB. District test (Stephansplatz 1, Seestadt 22, Grinzing 19, Schwechat 0) passes.

## S4 — Scenario 1, baseline, built-in engine, finisher

`cargo test -p vienna-scenarios`: 9 tests pass with ChRouter (baseline targets, D3 no 2-vehicle plan, D5 skills/capacity, LS global 5 s ≤ 0.90 × baseline, regional, re-sequence, pin, determinism, all scenarios build).

`cargo xtask scenario-report --seconds 10 --runs 5` (local-search + finisher):
```
== vienna-morning-wave (36 jobs, 6 vehicles)
  baseline                     cost  1953.72 € ·  321.1 km · veh 6/6 · trips  6 · wait  264 min · breaches 2 · unassigned 0 · CO₂  196.2 kg · max drive 2.5 h
  local-search 10s #1          cost  1219.21 € ·  187.7 km · veh 3/6 · trips  7 · wait    0 min · breaches 0 · unassigned 0 · CO₂  115.3 kg · 62 % of baseline · 3 multi-trip
  local-search 10s #2          cost  1200.50 € ·  172.5 km · veh 3/6 · trips  6 · wait    7 min · breaches 0 · unassigned 0 · CO₂  110.9 kg · 61 % of baseline · 3 multi-trip
  local-search 10s #3          cost  1212.22 € ·  184.7 km · veh 3/6 · trips  5 · wait    8 min · breaches 0 · unassigned 0 · CO₂  119.4 kg · 62 % of baseline · 2 multi-trip
  local-search 10s #4          cost  1216.43 € ·  183.7 km · veh 3/6 · trips  5 · wait   21 min · breaches 0 · unassigned 0 · CO₂  118.7 kg · 62 % of baseline · 2 multi-trip
  local-search 10s #5          cost  1254.62 € ·  221.2 km · veh 3/6 · trips  5 · wait    0 min · breaches 0 · unassigned 0 · CO₂  134.0 kg · 64 % of baseline · 2 multi-trip
```

Appendix D scenario 1: target 1 ✓ (6 vehicles, 1 trip each, 2 violations, 0 unassigned) · 2 ✓ (5/5: 0/0, 3 vehicles, 61–64 %, multi-trip 5/5) · 3 ✓ (test) · 4 ✓ (264 min) · 5 ✓ (test) · 6 ✗ measured 2.5 h.

## S5 — Server

`cargo test -p vienna-server`: 15 API integration tests (sessions, every EditOp incl. new trip, 409 stale/solving, 422 break move / K5, undo/redo/reset + truncation, global SSE started/progress/incumbent/completed, regional, substitution, cancel < 1.5 s, queue position, geometries, Range 206/416/HEAD, glyph fallback, robots, SPA fallback, gzip on API but not tiles/SSE) + 1 range unit test + store tests (MemStore; PgStore against PostgreSQL 16 at 127.0.0.1:54329) — all pass.
Release binary 71.1 MB (assets embedded). Startup 0.30 s (routing load 0.13 s, scenarios 0.15 s).
`node scripts/smoke.mjs` against the release binary with `DATABASE_URL`: SMOKE OK in 2.1 s (events started 1, progress 10, incumbent 4, completed 1; applied, 3 vehicles, 0 breaches).
Restart: `GET /sessions/{id}` after a server restart returns seq 2 (optimize) — session survives.

## S6–S8 — Frontend shell, map, tree, drag-and-drop, Gantt, KPIs, live solving

`npm run typecheck`, `npm test` (13 vitest unit tests: positionAt ×8, moves ×5), string lint, `npm run build` — pass. Bundle 1.48 MB JS (420 kB gzip) + MapLibre worker 557 kB.
Playwright (Chromium, 1920×1080, SwiftShader) against the release binary: `s6-map` ✓ (routes source features = plan legs, basemap road features rendered, no console errors, no foreign requests), `s7-edit` ✓ (36 stop rows; pointer drags T1→T2 index 2, C01 onto T1 → MissingSkill pill + breaches up + red Gantt outline + map violated flag; drop on New trip of V1 → reload row, 2 trips; undo ×3, redo, reset → baseline KPIs), `s8-solve` ✓ (Optimize 5 s with preview frames, 0 breaches, cost below baseline; regional on two ticked tours leaves the other four identical; re-sequence + undo).
Screenshots: artifacts/s6-map.png, s7-baseline.png, s7-violation.png, s7-new-trip.png, s8-live.png, s8-optimized.png.

## S9 — vrp-core engine

`cargo test --release -p vrp-engine-core` (ChRouter, scenario 1, 2 tests in parallel): 5 passed.
- 5 × 5 s global through the pipeline: evaluator cost 1370 / 1266 / 1217 / 1311 / 1239 € (baseline 1954 €), 3–4 vehicles, 0 violations, 0 unassigned, multi-trip in 5/5. Engine-only plans (single trips, before the finisher) cost 1722–1878 € — the finisher's merge_trips + local search do the rest.
- cancel after 1 s returned in 1.06 s; a 2 s limit took 2.0004 s; 4 incumbents and 34 progress ticks in a 5 s run.
`scenario-report` 10 s: vrp-core 1213 € / 1226 € (62–63 % of baseline, 3 vehicles, 0 breaches).
`scripts/smoke.mjs` (default engine vrp-core) OK; `e2e/s8-solve.spec.ts` OK.

## S10 — M1 package

`scripts/run.sh` written. Single-binary proof: binary (76.2 MB) copied to an empty directory, started with only `DATABASE_URL`: ready in 0.30 s; `node scripts/smoke.mjs` OK; edit latency p50 9.7 ms / p95 10.6 ms (Postgres); Playwright s6, s7, s8 all pass (after fixing a store race on `completed` and making the test wait on a run counter). Screenshots in `artifacts/m1/`. `docs/M1-REPORT.md` written. README first version.

## S11 — Playback

`positionAt` unit tests (8) pass. `e2e/s11-playback.spec.ts` ✓: truck feature lies < 30 m from T1's second leg geometry at a mid-leg time; playhead x matches the scale (< 2 px); 1 s at 300× advances the clock by 300 s ± 25 % with < 5 React renders of App and Gantt during the second.

## S12 — Freeze and breakdown

Backend (`crates/vienna-server/tests/midshift.rs`): freeze at 07:00 with breakdown of T1 → disabled, route = prefix, remaining stops unassigned; K1 (locked stop moved) 422; K3 (on-board delivery to another vehicle) 422; K4 (fresh delivery into an on-road vehicle's current trip) 422, accepted with `to_new_trip`; pure pickup into the current trip accepted and capacity-evaluated; freezing earlier → 422 `invalid_freeze`; undo restores the unfrozen entry — all pass.
Frontend: `e2e/s12-freeze.spec.ts` ✓ (clock 09:15, freeze with breakdown of an on-road truck from the scrubber menu, lock icons, pool grew, out-of-service badge, K4 drop refused with the Appendix F sentence as toast, undo removes the freeze). Fix: the scrubber strip now sits above the Gantt SVG (it was not clickable). Screenshot artifacts/s12-frozen.png.

## S13 — Rush orders

Backend: `rush_orders` API test (origin rush, delivery 0, window [at, at+3 h], district 22 from the polygons, location appended, problem_rev 1, outside bbox → 422 `not_routable`, undo → rev 0 without R01, redo, 13th order → 422 `inject_limit`) and `injected_matrix_is_square_and_finite` — pass.
Frontend: `e2e/s13-rush.spec.ts` ✓ (toggle, map click at 16.3585/48.2033, preset Café empties → R01 with RUSH tag in Unassigned, dragged onto V1 → accepted). The new pin pulses once (feature-state transition) and keeps the rush ring.

## S14 — Mid-shift optimisation

Fixture = scenario 3 builder (scenario 1 → deterministic local search seed 7 / 6000 evaluations → finish → freeze 09:15 with the used truck with the most unlocked stops → rush orders R01–R03). `crates/vrp-engine-core/tests/midshift.rs` (ChRouter): fixture frozen with exactly one disabled vehicle and ≥ 4 unassigned, K1–K5 hold; local-search 5 × 5 s: 0 violations, unassigned 0 in 5/5 (1731.13 € each); vrp-core residual mapping (cases A/B/C, `__pin`/`__fresh` skills, start at the last locked stop with reduced capacity, fixed cost 0) 5 × 5 s: 0 violations, unassigned 0 in 5/5 (1731.13 € each; frozen plan with 11 open orders: 1092.52 €). Fresh deliveries on on-road vehicles only after a reload. Server: `mid_shift = true` for vrp-core; API test confirms a frozen session runs vrp-core without substitution.

## S15 — Scenarios 2 and 3

Scenario 2 baseline: 4 vehicles, 7 trips, 3 violations, 0 unassigned (target 7 ✓). `scenario-report --scenario innere-stadt-crunch --runs 5`: local-search 637.4–637.5 €, vrp-core 637.4–639.3 € (71 % of baseline), 0 breaches, 0 unassigned, 3 vehicles and a van with ≥ 2 trips in 10/10 runs (target 7 ✓). Target 8 test ✓.
Scenario 3: frozen at 09:15, one disabled vehicle, 11 unassigned, K1–K5 hold (target 9 ✓); global 5–10 s: 0 unassigned and 0 violations in 5/5 runs for both engines (target 10 ✓).
`e2e/m2.spec.ts` ✓: scenario 1 optimize → 09:15 freeze with breakdown → rush order by map click → optimize → Unassigned 0, Breaches 0; scenario 3 opens frozen with ≥ 4 open orders → optimize → 0 unassigned; scenario 2 optimize → a vehicle with two trips, 0 breaches. Screenshots in `artifacts/m2/`.

## S16 — Gantt drag-and-drop, zoom and pan

`e2e/s16-gantt.spec.ts` ✓: a T1 block dragged into lane T2 near 10:00 (ghost + insertion marker) → the stop is under T2 in the tree; wheel zoom widens a 30-minute cell by > 30 %; dragging the axis pans; *Reset zoom* restores the 10-hour domain. Unit test `moves.test.ts` proves tree and Gantt build identical `MoveItem` requests for the same move. Fix: the non-passive wheel listener is attached once the plan (and the SVG) exists.

## S17 — Map extras

`e2e/s17-map.spec.ts` ✓: Districts (on by default) toggles `district-lines`/`district-numbers`; Names shows `stop-names` from zoom 14; 3D sets pitch 50° and adds a `fill-extrusion` layer on the buildings source layer (height attribute, 10 m fallback), off resets pitch/bearing; selecting a vehicle card fits the map to its legs (centre moves); Solo hides the other tours' stops (rendered stop features drop) and draws their routes at 12 % opacity. Buildings layer visible from zoom 14 in the Appendix C tokens. Screenshots s17-3d.png, s17-solo.png.

## S18 — Pins and edit polish

`e2e/s18-pins.spec.ts` ✓: pin toggle on a V2 stop (hover icon, solid when pinned), pin glyph in its Gantt block, `pinned` dot on the map pin, inspector shows "pinned to V2"; Optimize (vrp-core, 5 s) keeps it on V2; Optimize selected on two other tours leaves V2 identical; unpin. Dragging a pinned stop elsewhere is refused client-side ("pinned to V2 — unpin first", unit-tested in `moves.test.ts`) and server-side (K5 API test). `Delete` removes a selected break/reload row.

## S19 — German and English

`src/i18n`: typed keys (`de.ts` is `Record<Key, string>`, so a missing key fails `tsc`), `t(key, args)`, `Intl` with en-GB / de-AT, language from `navigator.language`, persisted, `<html lang>` updated. All UI strings, violation pills, constraint sentences (K1–K5), toasts and history labels (`labelText`, shown in the Undo tooltip) go through `t`; scenario titles from `LocalizedText`; basemap labels stay German. `npm run lint:strings` fails the build on untranslated JSX text in `src/components`.
`e2e/s19-i18n.spec.ts` ✓ (Optimieren / Kosten / decimal comma, back to English) and ✓ no ribbon element outside its box and no clipped button in German at 1440×900. KPI units moved into the tile labels so values fit at 1440 px.

## S20 — Public hosting

Server guards (§5.8) active: per-IP token bucket for session creation (`TRUST_PROXY` → last X-Forwarded-For hop), `MAX_SESSIONS`, TTL sweeper every 10 min (+ cache eviction), 64 KB body limit, history ≤ 200, ≤ 12 rush orders, fixed time limits, `nosniff`, `no-referrer`, CSP (`'self'`, `blob:` workers/images, `data:` images, inline styles), `X-Robots-Tag: noindex` + `<meta name="robots">`, `robots.txt`, SSE keep-alive comment every 15 s, client IPs never logged.
`crates/vienna-server/tests/guards.rs`: 11th session in a minute → 429; MAX_SESSIONS → 429 busy; 70 KB body → 413; headers present; sweeper with TTL 0 deletes the session; one solve slot → three sessions' runs complete FIFO with `queued` events — 6/6 pass.
Load sanity (`node scripts/load.mjs`, `MAX_CONCURRENT_SOLVES=2`): 20 sessions × one 2 s solve → 20/20 completed, 18 queued, total 20.1 s, peak RSS 367 MB.
About dialog (what, how, simplified, technology, attributions, author/imprint from env). Full Playwright suite (13 specs) passes with the CSP on; `s20-about` asserts no CSP console violation.
Deployment files written, syntax-reviewed only (no caddy/nginx/docker on this machine): `deploy/Caddyfile`, `deploy/nginx.conf`, `deploy/vienna-vrp.service`, `Dockerfile`, compose profile `app`, `deploy/README.md`.

## S21 — OpenAPI and documents

`utoipa` 5.5: `ToSchema` on all API view types (domain types documented as objects), `#[utoipa::path]` on every handler, `GET /api/v1/openapi.json` (OpenAPI 3.1). Router paths come from `vienna_server::paths`; `tests/openapi.rs` ✓: the document parses, its path set equals `paths::ALL`, and every documented method/path is actually routed. `docs/ARCHITECTURE.md`, `docs/SOLVER-INTERFACE.md` (incl. VROOM worked example and the multi-compartment extension) written; `scripts/doc-check.sh` ✓ (all named types, functions, endpoints and env vars exist in the sources; vrp-core names checked against its pinned source). README final.

## S22 — Final gate

`e2e/storyline.spec.ts` ✓: §1.1 steps 1–10 at 1920×1080 in one run (baseline 6 vehicles / 2 breaches → Gantt drag of C01 onto T1 shows MissingSkill in tree, Gantt and map → undo → Optimize 10 s with live previews: fewer vehicles, 0 breaches, lower cost and CO₂ → Optimize selected + Re-sequence → play at 300×, scrub to 09:15 → freeze with breakdown → rush order by map click (clock stays at 09:15) → Optimize: 0 open, 0 breaches, fresh goods only after a reload → Innere Stadt and Mid-shift disruption (opens frozen) → German, districts, 3D) and steps 1–3 at 1440×900 ✓. Fix found by the storyline: reloading the same session after an injection reset the clock to the scenario start.
`scripts/check.sh` OK. Final binary (76.9 MB) from an empty directory with PostgreSQL: ready in 0.28 s, smoke OK, edit p50 10.1 ms / p95 11.0 ms, all 15 Playwright specs pass, RSS 344 MB idle / 372 MB after the suite. `docs/M3-REPORT.md` written.
