# VIENNA DISPATCH

A login-free, fully offline dispatch control room for beverage and fresh-goods deliveries in Vienna: tours on the real road network, every breach of time windows, capacities, skills and EU driving-time rules, manual planning by drag-and-drop, two optimisation engines behind one solver interface, and a shift that can be played, frozen, disrupted and re-planned.

One Rust binary serves the API, the React UI, the vector basemap and the routing graph. No request leaves the machine.

![Optimised plan](artifacts/m1/04-optimized.png)

## Quick start

```bash
scripts/run.sh        # database (if available), bake if needed, UI build, release build, run
# → http://127.0.0.1:8080
```

Prerequisites: Rust ≥ 1.85 (edition 2024), Node ≥ 22 + npm, git. Optional: PostgreSQL — via `docker compose up -d db`, or without Docker via `scripts/pg.sh start` (a user-level cluster on `127.0.0.1:54329` built from the system's PostgreSQL binaries). Without a database the server keeps sessions in memory.

| Command | What it does |
|---|---|
| `scripts/run.sh` | Everything, as above |
| `scripts/dev.sh` | Database + server on :8080 + Vite on :5173 (hot reload, API proxied) |
| `scripts/check.sh` | fmt, clippy (pedantic, zero warnings), all Rust tests, generated TS types, frontend typecheck + unit tests + string lint + build |
| `scripts/e2e.sh [spec…]` | Builds UI and binary, restarts the server, runs Playwright (Chromium, software WebGL) |
| `node scripts/smoke.mjs` | Health → session → edit → undo → 2 s solve over SSE → asserts 0 breaches |
| `cargo xtask bake all` | Downloads and bakes routing graph, basemap, glyphs, sprites, district polygons into `baked/` (cached in `.cache/`) |
| `cargo xtask scenario-report` | KPIs of every scenario's baseline and of global solves per engine |

## Re-baking

`cargo xtask bake routing|tiles|districts|all`. Inputs: Geofabrik Austria extract (fallback BBBike Wien), the newest Protomaps daily build (`pmtiles extract`, bbox `16.17,48.10,16.59,48.33`, z ≤ 15), `protomaps/basemaps-assets` (dark sprites, Noto Sans glyphs), Vienna's open-data WFS for the 23 district polygons. `baked/manifest.json` records sources, timestamps, sizes, hashes and the routing `graph_version`; sessions built on another graph version are discarded at startup.

## Configuration

Environment variables (all optional): `BIND_ADDR` (127.0.0.1:8080), `DATABASE_URL`, `MAX_CONCURRENT_SOLVES`, `SOLVER_THREADS`, `MAX_SESSIONS`, `SESSION_TTL_HOURS`, `RATE_SESSIONS_PER_MIN`, `TRUST_PROXY`, `AUTHOR_NAME`, `AUTHOR_URL`, `IMPRINT_URL`. See `.env.example`.

## Layout

```text
crates/vrp-domain        types, evaluator (single source of truth), constraints K1–K5, freeze, solver trait,
                         finisher, local search, edit operations — no I/O
crates/vrp-engine-core   vrp-core 1.25.0 adapter (sub-problem, residual mid-shift mapping, deadline/cancel)
crates/vienna-routing    Router trait, contraction-hierarchy router over the baked OSM graph, haversine fallback
crates/vienna-scenarios  three scenarios, naive baseline generator, rush-order injection
crates/vienna-server     axum app, memory/Postgres stores, runs + SSE, tiles, guards; binary `vienna-vrp`
crates/xtask             bake pipeline and scenario report
frontend/                React + zustand + MapLibre/PMTiles + @dnd-kit; e2e specs in frontend/e2e
docs/                    spec, decisions, blockers, progress, milestone reports
```

## Troubleshooting

- *Blank map*: check `GET /tiles/vienna.pmtiles` returns 200/206; re-run `cargo xtask bake tiles`.
- *Straight-line routes*: no baked routing graph — the server logs `HaversineRouter (degraded)`.
- *Session lost after a restart*: memory store; set `DATABASE_URL`.
- *Stale UI after a frontend change*: build the frontend before `cargo build --release` (the UI is embedded).

Attributions: see [NOTICE.md](NOTICE.md).
