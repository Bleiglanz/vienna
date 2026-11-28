# VIENNA DISPATCH

**A dispatch control room for beverage and fresh-goods deliveries in Vienna — planned on the real road network, fully offline, in one Rust binary.**

**Live demo: <https://vienna.bleiglanz.info>** — no login; each visitor gets a private session.

VIENNA DISPATCH plans delivery tours for a small fleet of trucks and vans, shows every breach of time windows, capacities, vehicle equipment and EU driving-time rules the moment it happens, and lets a dispatcher fix plans by hand or with an optimiser. The shift can then be played forward, frozen at any minute, disrupted by a breakdown or a rush order, and re-planned — without ever changing what has already been driven.

![Optimised plan](artifacts/m1/04-optimized.png)

---

## Contents

- [The five-minute tour](#the-five-minute-tour)
- [Features](#features)
- [Scenarios](#scenarios)
- [How it works](#how-it-works)
- [Optimisation engines](#optimisation-engines)
- [Running it](#running-it)
- [Development](#development)
- [Testing](#testing)
- [Baking the offline data](#baking-the-offline-data)
- [Configuration](#configuration)
- [HTTP API](#http-api)
- [Deployment](#deployment)
- [Repository layout](#repository-layout)
- [Measured numbers](#measured-numbers)
- [Limitations](#limitations)
- [Documentation](#documentation)
- [Attributions and license](#attributions-and-license)

---

## The five-minute tour

1. **Open the page.** Scenario *Morning wave*: a manual-looking plan, 6 vehicles, two breaches shown in red.
2. **Drag a stop onto an unsuitable vehicle** — e.g. a café in the pedestrian zone onto an 18 t truck. The violation (`no Inner-city permit`) appears at once in the tour tree, the Gantt chart and on the map. *Undo* (Ctrl+Z).
3. **Optimize** (10 s). The cost curve falls and the routes are redrawn about twice a second. Result: fewer vehicles (some drive a second trip after reloading at the depot), no breaches, lower cost and CO₂.
4. **Tick two tours → *Optimize selected***, then **Re-sequence** (order within each trip only).
5. **Press play**: trucks move along the streets. Scrub to 09:15 on the time line above the Gantt chart.
6. **Freeze here … with breakdown of** a truck that is on the road: everything already driven is locked; that truck's remaining stops fall into *Unassigned*.
7. **Rush order**: click the map, pick a preset — a pickup order lands in *Unassigned*.
8. **Optimize** again: everything is assigned. Trucks on the road only take what they physically carry; fresh goods go out on a trip that starts at a depot.
9. **Switch scenario**: *Innere Stadt* (vans, tight windows, empties backhaul, reloads) and *Mid-shift disruption* (opens already frozen).
10. **Toggle** German / English, the district overlay and 3D.

| | |
|---|---|
| ![Baseline](artifacts/m3/01-baseline.png) | ![A violation shown everywhere at once](artifacts/m3/02-violation.png) |
| ![Live optimisation](artifacts/m3/03-live-optimize.png) | ![Frozen at 09:15 with a breakdown](artifacts/m3/06-freeze-breakdown.png) |
| ![Rush order by map click](artifacts/m3/07-rush-order.png) | ![German UI and 3D](artifacts/m3/10-german-3d.png) |

## Features

**Planning by hand**
- Tour tree with one card per vehicle: equipment chips, peak weight / crate / pallet utilisation, driving-time meter (`2:48 / 4:30`), depart–back, trips, cost.
- Drag-and-drop between tours, onto *New trip* (adds a reload at the depot) and into *Unassigned* — in the tree **and** directly in the Gantt chart (same request either way).
- Breaks and reloads as rows you can move or remove; *Add break* places EU breaks automatically.
- Pins: a pinned stop stays on its vehicle through every optimisation.
- Linear undo / redo / reset (Ctrl+Z, Ctrl+Shift+Z), including freezes and rush orders.

**Seeing problems**
- Every violation as a pill in the tree, a red outline in the Gantt chart and a red halo on the map: late arrival, capacity in kg / crates / pallets (returned empties share the space), missing tail lift / chilling / inner-city permit, shift overrun, more than 4.5 h of driving without a 45-minute break.
- Seven KPI tiles with deltas against the starting plan: cost, distance, vehicles (and trips), idle wait, breaches, CO₂, cost per stop.
- Inspector for the selected stop (window, arrival, wait, service, load after, driving since break, pin, goods on board) or tour (totals).

**Optimising**
- *Optimize* (all tours), *Optimize selected* (ticked tours only), *Re-sequence* (order within each trip).
- Two engines, `vrp-core` 1.25 and a built-in local search, selectable in the ribbon; time limit 2 / 5 / 10 / 30 s.
- Live previews: the best plan so far streams to the browser (Server-Sent Events) and is drawn on map, Gantt and tree.
- Capability negotiation made visible: if an engine cannot do a task (e.g. vrp-core has no re-sequencing), the server uses the local search and says so.
- The result is applied only if it is no worse in (breaches, unassigned, cost) — otherwise the current plan is kept.

**Shift in motion**
- Playback at 1× – 300×, trucks moving along the real street geometry, served stops ticked off.
- *Freeze here* locks what has been driven; *… with breakdown of* takes a vehicle out of service.
- Rush pickups placed by clicking the map (three presets), undoable.
- Mid-shift re-optimisation respects locked stops, goods already on board and broken-down vehicles; fresh goods only leave from a depot.

**Map**
- Offline vector basemap of Vienna (dark style), district boundaries and numbers, buildings, 3D extrusions, customer names, fit-to-tour, solo mode (fade all other tours).

**Public-demo hardening**
- No login, no cookies, no tracking; per-IP rate limit for new sessions, session cap and expiry, FIFO solve queue, request-size limits, strict Content-Security-Policy, `noindex`.
- German and English UI (browser language by default), all strings in typed dictionaries.

## Scenarios

| Scenario | Content | Starting plan | Optimised (10 s) |
|---|---|---|---|
| **Morning wave** | 36 stops across all 23 districts: inner-city cafés, gastronomy (some chilled), hotels, supermarkets, beverage markets, Heurigen. 3 trucks (18 t, tail lift), 3 vans (3.5 t, chilled, inner-city permit), 2 depots | 6 vehicles, 2 breaches, €1,954 | 3 vehicles, 0 breaches, ≈ €1,190–1,400 (61–72 %) |
| **Innere Stadt** | 20 district-1 cafés that return more empties than they receive, plus 8 ring stops; 3 vans + 1 truck | 4 vehicles, 7 trips, 3 breaches, €900 | 3 vehicles, vans on two trips, 0 breaches, ≈ €637 |
| **Mid-shift disruption** | *Morning wave* optimised, frozen at 09:15, the busiest truck broken down, three rush pickups just in | 11 open orders | all assigned, 0 breaches |

Customer names are generic and do not refer to real businesses. Demands are drawn deterministically (seed `20261128`) from per-kind templates.

## How it works

```text
                     browser (React, zustand, MapLibre + PMTiles, @dnd-kit)
                      │  JSON /api/v1        │  SSE …/runs/{run_id}/events     │  /tiles/* (HTTP Range)
┌─────────────────────┴──────────────────────┴─────────────────────────────────┴───────────┐
│ vienna-vrp — one binary (axum)                                                            │
│   sessions & history ── memory store | PostgreSQL                                         │
│   solve queue ── spawn_blocking: engine → finisher → checks → apply rule ── SSE           │
│   embedded: built UI, vector tiles, glyphs, sprites, district polygons, routing graph     │
│                                                                                           │
│   vrp-domain        evaluate() · constraints K1–K5 · freeze · edits · finisher · local search │
│   vrp-engine-core   vrp-core 1.25 adapter                                                  │
│   vienna-routing    contraction hierarchies over OpenStreetMap · snapping · districts      │
│   vienna-scenarios  scenarios · naive baseline · rush orders                               │
└──────────────────────────────────────────────────────────────────────────────────────────┘
```

**The evaluator is the single source of truth.** A plan is only an assignment — per vehicle an ordered list of stops, breaks and reloads, plus a pool of unassigned orders. Every time, load, cost, CO₂ figure and violation is derived by one function, `evaluate()`. Users and engines only ever produce plans; no number reaches the screen without passing through `evaluate()`, and the local search optimises exactly the same function.

**Evaluation rules in brief.** A tour leaves its depot no earlier than needed to avoid waiting at the first stop; each trip loads its deliveries at the depot; empties are picked up and occupy the same capacity; a reload returns to the depot, unloads, and loads the next trip; a 45-minute break resets the driving counter. Cost = fixed cost + €/km + €/h over the tour.

**Routing.** OpenStreetMap is baked into a contraction-hierarchy graph per profile (18 t truck, 3.5 t van) with speeds, access, weight and height restrictions and one-way streets. Distance/duration matrices and the drawn route geometries come from the same graph.

**Mid-shift rules.** Freezing turns the clock time into hard constraints: driven work is locked (K1), a broken-down vehicle keeps only its past (K2), goods on board stay on their truck's current trip (K3), goods not on any truck need a trip from a depot (K4), pinned stops stay put (K5). Every edit and every engine result is checked against them.

More in [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## Optimisation engines

Both engines implement one synchronous trait, `VrpSolver`, with a **capability manifest**. Missing *hard* capabilities (mode, mid-shift, pins) make the server substitute the built-in engine and say so; missing *soft* capabilities (multiple trips, EU breaks) are filled in by an engine-independent **finisher** that also inserts leftover orders and polishes the result with a local search inside the task's scope. After that, every result is validated, checked against K1–K5 and against its scope before the apply rule decides.

| | `local-search` (built in) | `vrp-core` 1.25 |
|---|---|---|
| Global / selected tours / re-sequence | ✓ / ✓ / ✓ | ✓ / ✓ / — (substituted) |
| Pickup + delivery, 3 capacity dimensions, skills, pins | ✓ | ✓ |
| Mid-shift (locked prefixes, goods on board, breakdowns) | ✓ | ✓ (residual problem) |
| Multiple trips, EU breaks | ✓ itself | via the finisher |
| Live previews | ✓ | ✓ |

The vrp-core adapter solves the scope as a single-trip sub-problem; for mid-shift tasks vehicles start where they are (or at the depot) with their remaining capacity, and the K3/K4/K5 rules are encoded as skills. A millisecond deadline, cancel, progress and live previews come from a custom termination object. [docs/SOLVER-INTERFACE.md](docs/SOLVER-INTERFACE.md) explains the interface, walks through adding VROOM as a third engine, and sketches a multi-compartment extension.

## Running it

Prerequisites: Rust ≥ 1.85 (edition 2024), Node ≥ 22 + npm, git. Optional: PostgreSQL.

```bash
git clone https://github.com/Bleiglanz/vienna.git && cd vienna
scripts/run.sh          # bakes offline data on first run, builds UI and binary, starts the server
# → http://127.0.0.1:8080
```

The first run downloads about 900 MB (OpenStreetMap extract for Austria, basemap tiles, fonts, district boundaries) into `.cache/` and bakes them into `baked/` — once. After that the build and the running binary are fully offline.

Database: `scripts/run.sh` uses `docker compose up -d db` if Docker is available, otherwise `scripts/pg.sh start` (a user-level PostgreSQL cluster on `127.0.0.1:54329` created from the system's PostgreSQL binaries, no root needed), otherwise an in-memory store (sessions are lost on restart).

## Development

```bash
scripts/dev.sh          # database + server on :8080 + Vite dev server on :5173 (hot reload, API proxied)
```

- Rust workspace in `crates/`, strict lints (`clippy::pedantic`, no `unwrap`/`expect`/`panic`, `unsafe` forbidden).
- TypeScript types for every API type are generated from the Rust types (`ts-rs`): `scripts/gen-types.sh` → `frontend/src/types/generated/`.
- Frontend: React 19, zustand, MapLibre GL 6 + PMTiles, @dnd-kit, Tailwind 4. The playback clock lives outside React so playback does not re-render the UI per frame.
- `cargo xtask scenario-report` prints baseline and optimised KPIs per scenario and engine.

## Testing

```bash
scripts/check.sh        # fmt · clippy -D warnings · all Rust tests · generated types up to date ·
                        # frontend typecheck · unit tests · untranslated-string lint · build
scripts/e2e.sh          # builds everything, starts the server, runs all Playwright specs
node scripts/smoke.mjs [url]     # health → session → edit → undo → 2 s solve over SSE → 0 breaches
node scripts/latency.mjs [url]   # 50 edits, p50/p95
node scripts/load.mjs [url] 20   # 20 sessions × one 2 s solve
```

- **Rust** (~130 tests): hand-computed evaluator cases, freeze cases and K1–K5, plan invariants, a 300-plan property test, routing against the baked graph, scenario calibration targets, both engines through the full pipeline (incl. 5 × 5 s runs, cancel latency, time-limit accuracy, mid-shift fixture), HTTP API integration tests (memory store and PostgreSQL), hosting guards, OpenAPI-vs-router check.
- **Frontend unit** (vitest): vehicle positions during playback, drag-and-drop index arithmetic shared by tree and Gantt.
- **End-to-end** (Playwright, Chromium with software WebGL, 15 specs): map rendering with no foreign requests, drag-and-drop, live solving, playback, freeze, rush orders, Gantt drag/zoom, map extras, pins, both languages incl. a no-overflow check at 1440×900, CSP, and the complete ten-step storyline above.

## Baking the offline data

```bash
cargo xtask bake routing|tiles|districts|all
```

| Output (`baked/`) | Source | Processing |
|---|---|---|
| `vienna_routing.bin.zst` | Geofabrik Austria extract (fallback: BBBike Wien) | drivable ways in the bbox 16.17–16.59 E / 48.10–48.33 N, per-profile speeds and restrictions, largest strongly connected component, contraction hierarchies, 500-route self-test |
| `vienna.pmtiles` | newest Protomaps daily build | `pmtiles extract`, zoom ≤ 15 |
| `glyphs/`, `sprites/` | protomaps/basemaps-assets | only the fonts the dark style uses |
| `districts.geojson` | Stadt Wien open data (WFS) | 23 polygons, simplified to 5 m |
| `manifest.json` | — | sources, timestamps, sizes, hashes, routing `graph_version` |

Sessions built on another routing-graph version are discarded at startup.

## Configuration

All optional, via environment variables (see `.env.example`):

| Variable | Default | Meaning |
|---|---|---|
| `BIND_ADDR` | `127.0.0.1:8080` | listen address (put a TLS reverse proxy in front) |
| `DATABASE_URL` | unset → memory | PostgreSQL connection; migrations run at startup |
| `MAX_CONCURRENT_SOLVES` | cores / 2 | parallel solve slots; further runs queue FIFO (> 8 waiting → 429) |
| `SOLVER_THREADS` | 2 | threads per vrp-core run |
| `MAX_SESSIONS` | 500 | cap on stored sessions |
| `SESSION_TTL_HOURS` | 24 | idle sessions are deleted |
| `RATE_SESSIONS_PER_MIN` | 10 | new sessions per client IP and minute |
| `TRUST_PROXY` | 0 | `1` → client IP from the last `X-Forwarded-For` hop |
| `AUTHOR_NAME`, `AUTHOR_URL`, `CONTACT_EMAIL`, `IMPRINT_URL` | unset | shown in the footer, About dialog and map attribution |

## HTTP API

The OpenAPI 3.1 document is served at `GET /api/v1/openapi.json`. Overview:

| Endpoint | Purpose |
|---|---|
| `GET /api/v1/health` · `GET /api/v1/scenarios` | status, engines, scenario list |
| `POST /api/v1/sessions` · `GET /api/v1/sessions/{id}` | create / load a session |
| `POST …/edit` · `…/undo` · `…/redo` · `…/reset` | plan edits and history (optimistic concurrency via `base_seq`) |
| `POST …/freeze` · `…/inject` | freeze at a time (optionally with a breakdown), add a rush order |
| `POST …/geometries` | street geometry for route legs |
| `POST …/solve` · `GET …/runs/{run_id}/events` · `POST …/runs/{run_id}/cancel` | start a solve, follow it (SSE: queued, started, progress, incumbent, completed, failed), cancel |
| `GET /tiles/vienna.pmtiles` (Range), `/tiles/glyphs/…`, `/tiles/sprites/…`, `/tiles/districts.geojson` | map data |

## Deployment

`cargo build --release -p vienna-server` produces one self-contained binary (≈ 77 MB, UI and all map data embedded). The live demo runs on a 1 GB / 2 vCPU Google Compute Engine VM next to other services: systemd service with a memory cap, PostgreSQL, nginx with Let's Encrypt. Step-by-step instructions, nginx/Caddy/systemd files and sizing notes are in [deploy/README.md](deploy/README.md). A `Dockerfile` and a compose profile are provided but untested.

## Repository layout

```text
crates/vrp-domain          domain model, evaluator, constraints, freeze, edits, solver trait, finisher, local search (no I/O)
crates/vrp-engine-core     vrp-core 1.25.0 adapter
crates/vienna-routing      Router trait, contraction-hierarchy router, haversine fallback, districts
crates/vienna-scenarios    scenarios, naive baseline generator, rush-order injection
crates/vienna-server       axum app, stores, runs + SSE, tiles, guards, OpenAPI — binary `vienna-vrp`
crates/xtask               bake pipeline, scenario report
frontend/                  React UI (src/) and Playwright specs (e2e/)
migrations/                PostgreSQL schema
scripts/                   run, dev, check, e2e, smoke, latency, load, pg
deploy/                    nginx, Caddy, systemd, deployment guide
docs/                      architecture, solver interface, milestone reports, decisions, specification
artifacts/                 screenshots from the end-to-end runs
```

## Measured numbers

| | |
|---|---|
| Binary | ≈ 77 MB, ready in 0.3 s |
| Memory | ≈ 135–150 MB on a 2-vCPU VM; ≈ 260–340 MB on an 8-core machine (one path-search buffer per core) |
| Edit round trip | p50 1.4 ms (memory store), 10 ms (PostgreSQL) |
| Routing graph | 157 k vertices, 8.4 MB, loads in 0.13 s, ≈ 0.05 ms per route |
| Basemap | 39 MB vector tiles, zoom ≤ 15 |
| Bake | routing 13 s, tiles 21 s (after download) |
| Load | 20 sessions × 2 s solves with 2 slots: all done in 20.1 s |

## Limitations

- Breaks are one 45-minute block taken at a stop; the regulation's 15 + 30 split and breaks during a leg are not modelled. Waiting does not count as a break.
- No traffic, turn restrictions or time-dependent speeds.
- One hard time window per stop; every order is mandatory.
- Rush orders are pickups; the cargo of a broken-down truck is ignored (its remaining stops need goods from a depot).
- Multi-compartment vehicles are described in the solver-interface document, not implemented.
- vrp-core results vary with machine load; the built-in local search is steadier on these instances.

## Documentation

- [Architecture](docs/ARCHITECTURE.md) — components, the evaluation principle, edit and solve flows, data pipeline, mid-shift model, hosting guards
- [Solver interface](docs/SOLVER-INTERFACE.md) — trait, capabilities, scope, finisher, adding an engine (VROOM), multi-compartment extension
- [Deployment guide](deploy/README.md)
- Milestone reports: [M1](docs/M1-REPORT.md) · [M2](docs/M2-REPORT.md) · [M3](docs/M3-REPORT.md); [decision log](docs/DECISIONS.md); [progress log](docs/PROGRESS.md)
- [Specification](docs/spec/init-v3.md) the project was built from

## Attributions and license

Map data © OpenStreetMap contributors (ODbL) · basemap by Protomaps · district boundaries: Datenquelle Stadt Wien – data.wien.gv.at (CC BY 4.0) · Noto Sans, Inter, JetBrains Mono (SIL OFL) · vrp-core (Apache-2.0) · fast_paths, MapLibre GL and the other libraries under their own licenses. Details in [NOTICE.md](NOTICE.md).

No license has been chosen for this project's own code yet; until one is added, all rights are reserved by the author.
