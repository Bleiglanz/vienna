# VIENNA DISPATCH

A login-free, fully offline dispatch control room for beverage and fresh-goods deliveries in Vienna: tours on the real road network, every breach of time windows, capacities, skills and EU driving-time rules, manual planning by drag-and-drop, two optimisation engines behind one solver interface, and a shift that can be played, frozen, disrupted and re-planned.

One Rust binary serves the API, the React UI, the vector basemap and the routing graph. No request leaves the machine.

![Optimised plan](artifacts/m1/04-optimized.png)

## What it does

- **Plan by hand**: drag stops between tours, onto *New trip* (reload at the depot) or into *Unassigned* — in the tour tree or directly in the Gantt chart. Every breach (late arrival, capacity in kg/crates/pallets incl. returned empties, missing tail lift / chilling / inner-city permit, shift overrun, EU 4.5 h driving limit) shows at once in tree, Gantt and map.
- **Optimise**: global, only the ticked tours, or re-sequence within trips; engines `vrp-core` 1.25 and a built-in local search behind one interface with visible capability negotiation; live route previews twice a second; the result is applied only if it is no worse.
- **Shift in motion**: play the day (1×–300×) with trucks moving along the streets; *Freeze here* locks what has been driven; a breakdown sends a truck's remaining stops back to the pool; rush pickups are placed by clicking the map; re-optimisation respects goods on board and sends fresh goods out from a depot.
- **Three scenarios**: *Morning wave* (36 stops, 6 vehicles), *Innere Stadt* (vans, tight windows, empties backhaul, reloads), *Mid-shift disruption* (opens frozen at 09:15 with a broken truck and three rush orders).
- **Map**: offline vector basemap of Vienna, district overlay, buildings and 3D, customer names, fit-to-tour, solo mode. German and English.
- **Public demo ready**: no login, rate limits, solve queue, session expiry, strict CSP, OpenAPI at `/api/v1/openapi.json`.

| | |
|---|---|
| ![Baseline](artifacts/m1/01-baseline.png) | ![Violation](artifacts/m1/02-violation.png) |
| ![Live optimisation](artifacts/m1/03-live-optimize.png) | ![Frozen with breakdown](artifacts/m2/02-frozen-breakdown.png) |

Documents: [architecture](docs/ARCHITECTURE.md) · [solver interface](docs/SOLVER-INTERFACE.md) (incl. the multi-compartment extension) · [deployment](deploy/README.md) · milestone reports [M1](docs/M1-REPORT.md) · [M2](docs/M2-REPORT.md) · [M3](docs/M3-REPORT.md) · [decisions](docs/DECISIONS.md) · [specification](docs/spec/init-v3.md).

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

## Limitations

Breaks are one 45-minute block taken at a stop (the 15 + 30 split and breaks mid-leg are not modelled); no traffic, turn restrictions or time-dependent speeds; one hard time window per stop; rush orders are pickups; the cargo of a broken-down truck is ignored; multi-compartment vehicles are documented, not implemented; the Docker image and proxy configurations are provided but were not built or tested.

Attributions: see [NOTICE.md](NOTICE.md).
