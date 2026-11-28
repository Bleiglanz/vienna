# VIENNA DISPATCH — architecture

## 1. Components

```text
                      browser (React, zustand, MapLibre + PMTiles, @dnd-kit)
                       │  JSON /api/v1      │  SSE …/runs/{run_id}/events     │  /tiles/* (Range)
┌──────────────────────┴────────────────────┴─────────────────────────────────┴──────────────┐
│ vienna-vrp  (single binary, crate vienna-server, axum 0.8)                                    │
│                                                                                              │
│  api.rs ── state.rs (session cache) ── store.rs ── MemStore | PgStore (sqlx, migrations)     │
│     │                                                                                        │
│     ├── runs.rs  RunManager: FIFO queue, MAX_CONCURRENT_SOLVES slots, observer → SSE log      │
│     │      └── spawn_blocking → vrp_domain::pipeline::run(engine, task, observer)            │
│     ├── geometry.rs  leg polylines (CH route → Douglas–Peucker 2 m → cache)                  │
│     ├── assets.rs    rust-embed: frontend/dist + baked/ (pmtiles, glyphs, sprites, districts)│
│     └── guards.rs    rate limit, client IP; layers: body limit, CSP, nosniff, no-referrer    │
│                                                                                              │
│  vrp-domain        types · evaluate() · K1–K5 · freeze · edits · VrpSolver · finisher · LS   │
│  vrp-engine-core   vrp-core 1.25.0 adapter (scope, residual mid-shift mapping, deadline)     │
│  vienna-routing    Router trait · ChRouter (fast_paths CH + rstar snap) · HaversineRouter    │
│  vienna-scenarios  three scenarios · naive baseline · rush-order injection                   │
└──────────────────────────────────────────────────────────────────────────────────────────────┘
  xtask (build machine only): OSM → CH graph · Protomaps extract · sprites/glyphs · districts
```

| Crate | Responsibility | I/O |
|---|---|---|
| `vrp-domain` | All rules: `Problem`, `Plan`, `evaluate`, `place_breaks`, `check_constraints` (K1–K5), `freeze`, `apply_edit`, `VrpSolver`, `finish`, `merge_trips`, `LocalSearchSolver`, `pipeline::run` | none |
| `vrp-engine-core` | `VrpCoreSolver`: maps a task's scope onto vrp-core, millisecond deadline via `Quota` + custom `Termination`, progress and incumbents back to the observer | none |
| `vienna-routing` | `Router` trait (`snap`, `route`, `matrix`), `ChRouter` over the baked graph, `HaversineRouter` fallback, `Districts` point-in-polygon | reads the baked blob |
| `vienna-scenarios` | Appendix A data, demand generation (`SplitMix64`), `naive_baseline`, `inject_rush`, `build_all` | none |
| `vienna-server` | HTTP API, stores, runs + SSE, tiles, guards, OpenAPI; binary `vienna-vrp` | network, database |
| `xtask` | `bake routing|tiles|districts|all`, `scenario-report` | downloads (build machine) |

## 2. The plan-versus-evaluation principle

A `Plan` is only an assignment: per vehicle an ordered list of `RouteItem` (`Stop`, `Break`, `Reload`) plus the `unassigned` pool. Everything else — arrival, waiting, service start, loads after each stop, driving since the last break, legs, costs, CO₂, violations — is derived by `evaluate(problem, plan, shift)`. Users and engines only ever produce plans; the server never stores or shows a number that did not come from `evaluate` (R11). The same function (`eval_core`) runs inside the local search, so the optimiser optimises exactly what the user sees.

Evaluation rules in brief: a route departs at the shift start or later so that it does not wait at its first stop; each trip loads its deliveries at the depot; empties are picked up and occupy the same capacity; a `Reload` returns to the depot, unloads, and loads the next trip; a `Break` (45 min) resets the continuous-driving counter; driving more than 4.5 h without a break is a `DrivingLimitExceeded`. Costs are `fixed + €/km × km + €/h × (back − depart)`.

## 3. Flow of an edit

```text
drag in tree or Gantt ──► moveOp() (shared, index counted after removal)
  └─► client pre-check K1/K5 ──► POST …/edit { base_seq, op }
        server: base_seq == cursor? no run active?  (else 409)
        apply_edit: edit → normalize → validate → check_constraints (else 422 + ConstraintError)
        evaluate → new history entry (store) → PlanState ──► client replaces its state
```

History is linear: entries `seq = 0, 1, 2 …` and a cursor; a new entry drops everything above the cursor; at most 200 entries. Each entry stores plan, shift state and problem revision, so Undo also reverts a freeze or an injected rush order.

## 4. Flow of a solve

```text
POST …/solve { base_seq, mode, time_limit_ms, solver? }
  engine selection: requested (default vrp-core for global/regional, local-search for re-sequence)
     lacks a hard capability (mode, mid_shift, pins)? → local-search, substituted_from reported
  RunManager: queued (position) → slot → started
  spawn_blocking: pipeline::run
     engine.solve(task, observer)  ──► progress (≤ 150 ms) / incumbent (≤ 400 ms, place_breaks + evaluate) ──► SSE
     finish(): normalize · place_breaks (if !eu_breaks) · merge_trips (if !multi_trip) · strict insertion
               of the pool incl. "new trip" · local search within the scope until the deadline · normalize
     checks: validate · K1–K5 · check_scope
  apply rule: apply iff (violations, unassigned, cost) ≤ current, lexicographically
  completed { applied, reason, state }  (or failed)
```

Incumbents carry plans without geometry; the client asks for missing leg polylines (`…/geometries`) and draws straight lines until they arrive.

## 5. Baked-asset pipeline

`cargo xtask bake all` runs on the build machine and writes `baked/`:

| Asset | Source | Processing |
|---|---|---|
| `vienna_routing.bin.zst` | Geofabrik Austria (BBBike Wien fallback) | `osmpbf` parse; drivable highways; bbox 16.17–16.59 / 48.10–48.33; every node on a kept way is a vertex; per-profile speeds (Appendix B), access/hgv/maxweight/maxheight rules, oneway; largest SCC per profile (iterative Kosaraju); `fast_paths` CH; postcard + zstd 19; self-test of 500 random routes |
| `vienna.pmtiles` | newest Protomaps daily build | `pmtiles extract --bbox … --maxzoom=15`, header + `pmtiles show` validated |
| `glyphs/`, `sprites/` | `protomaps/basemaps-assets` | only the fontstacks the generated dark style uses |
| `districts.geojson` | Stadt Wien WFS `BEZIRKSGRENZEOGD` | 23 polygons, 6 decimals, 5 m simplification |
| `manifest.json` | — | sources, timestamps, sizes, sha256, `graph_version` |

The binary embeds `baked/` and the built UI with `rust-embed` and loads the large blobs once at startup. Sessions remember the `graph_version` they were built with; sessions of another version are deleted at startup.

## 6. Mid-shift model

*Freeze here* (`freeze`) turns the clock time into hard constraints:

| Rule | In plain words |
|---|---|
| K1 | What has been driven (and the stop a vehicle is currently driving to) is locked and cannot change. |
| K2 | A broken-down vehicle keeps only what it did before the breakdown; its remaining stops go to *Unassigned*. |
| K3 | Goods already on a truck stay on that truck and are delivered on its current trip. |
| K4 | Goods not on any truck ("fresh") need a trip that starts at a depot: an on-road vehicle can only take them after a reload. |
| K5 | A pinned stop stays on its vehicle. |

Pure pickups (rush orders) are restricted only by K1, K2 and K5. Both engines honour these rules: the local search checks them per move; the vrp-core adapter builds a *residual* problem — vehicles that have not started (A), vehicles out on a trip starting at their last locked stop with the remaining capacity and no fixed cost (B), vehicles back at the depot (C) — and encodes K3/K4/K5 as skills (`__pin:<vehicle>`, `__fresh`).

## 7. Hosting guards

No login and no cookies. Session creation is rate-limited per client IP (token bucket, `TRUST_PROXY` for the last `X-Forwarded-For` hop) and capped (`MAX_SESSIONS`); idle sessions expire (`SESSION_TTL_HOURS`, sweeper every 10 min). Solves run in `MAX_CONCURRENT_SOLVES` slots with a FIFO queue (more than 8 waiting → 429). Request bodies ≤ 64 KB, time limits only 2/5/10/30 s, ≤ 12 rush orders and ≤ 200 history entries per session. Responses carry a strict CSP (`'self'`, `blob:` workers, `data:`/`blob:` images), `nosniff`, `no-referrer`, `noindex`; `robots.txt` disallows everything. Client IPs are kept in memory for rate limiting only and never logged.

## 8. Simplifications

Breaks are taken at stops (never mid-leg) as one 45-minute block; waiting does not count as a break; the 15 + 30 split is not modelled. No turn restrictions, traffic or time-dependent speeds. One hard time window per stop; every order is mandatory. Rush orders are pickups. The cargo of a broken-down truck is ignored. Multi-compartment vehicles are described in `SOLVER-INTERFACE.md` but not implemented.
