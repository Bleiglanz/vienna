# init.md v3 — VIENNA DISPATCH · final specification and implementation plan

| | |
|---|---|
| Version | v3 (2026-11-28) — final. Supersedes v1 and v2 (both in `history/`). |
| Basis | v2 plus the answers in `history/init-v3-open-questions-answered.md`. Every answer is reflected in §2. |
| Status of earlier work | v2 was never executed. There is no code. This plan starts from an empty repository and is self-contained. |
| Audience | An autonomous coding agent ("the agent"), possibly several in parallel (§6.0). |
| Purpose of the product | A public, login-free demo for a job application at OPTITOOL: viewers are their engineers and HR. It must be robust, explainable and correct before it is clever. |

---

## 0. Agent contract

- **R1 — Questions only at milestone boundaries.** Inside a milestone never ask the human. Decide, and log one line in `docs/DECISIONS.md` (`stage | decision | reason`). At the end of M1, M2 and M3: write the milestone report, list at most five questions in it, stop, and wait for "continue".
- **R2 — Stage order.** Stages S0 … S22 (§6) in order, except where §6.0 allows parallel lanes. A stage starts only after the previous stage's *exit check* passed or its *fallback* was applied.
- **R3 — Evidence.** After each stage append to `docs/PROGRESS.md`: stage, commands, pass/fail, measured numbers.
- **R4 — Fallback rule.** If the same exit check still fails after **4 distinct fix attempts**, apply the stage's fallback, log it in `docs/BLOCKERS.md`, continue. A degraded demo is acceptable; a stalled run is not.
- **R5 — API truth is on disk.** For every library the pinned version's source (`~/.cargo/registry/src/*/<crate>-<ver>/`, `node_modules/<pkg>/`) is authoritative. Anything in this file marked *(verify)* is an expectation.
- **R6 — Numbers.** Values marked *expected* are estimates. Measure and report; never fake them, never loop trying to hit them.
- **R7 — Hygiene.** No `sudo`. Nothing installed outside `$HOME`. **No `git push`** — a remote does not exist yet. The running app makes no outbound network calls.
- **R8 — Commits.** One commit per finished stage: `S<n>: <summary>`. Parallel lanes work in git worktrees/branches and are merged by the integrating agent at the join points named in §6.0.
- **R9 — Scope guard.** §8 lists what must not be built.
- **R10 — Frozen contracts.** §5 is the contract between lanes. A change to §5 needs a `DECISIONS.md` entry, regenerated TypeScript types, and a note in the next milestone report.
- **R11 — Evaluator is truth.** Every number and every violation shown to a user comes from `evaluate()` (§5.2). No engine output is displayed or stored without passing through it and through the constraint checks of §5.3.

---

## 1. The product

### 1.1 Storyline (the acceptance scenario, about five minutes)

1. Open the URL. Scenario *Morning wave*: a manual-looking baseline, 6 vehicles, 2–3 breaches shown in red.
2. Drag a stop onto an unsuitable vehicle: the violation appears at once in tour tree, Gantt and map. Undo.
3. **Optimize** (10 s): the cost curve falls and the routes are redrawn about twice a second. Result: fewer vehicles (some drive a second trip after reloading), no breaches, lower cost and CO₂.
4. Tick two tours, **Optimize selected**. Then **Re-sequence**.
5. Press play: trucks move along the streets. Scrub to 09:15.
6. **Freeze here**, with a breakdown of a truck that is on the road: everything already driven is locked; that truck's remaining stops fall into *Unassigned*.
7. Click the map, pick a rush-order preset: a pickup order lands in *Unassigned*.
8. **Optimize**: everything is assigned again. Trucks on the road only take what they can physically carry; fresh goods go out on a trip that still starts at the depot.
9. Switch scenario: *Innere Stadt* (vans, tight windows, empties backhaul, reloads) and *Mid-shift disruption* (opens already frozen).
10. Toggle German/English, district overlay, 3D view.

### 1.2 Features by milestone

| Milestone | Contents |
|---|---|
| **M1 — Core** (S0–S10) | Offline Vienna map; scenario 1; tour tree, Gantt, 7 KPIs; drag-and-drop with violations; multi-trip (reload) and EU driving-break rules in the evaluator; engines `local-search` and `vrp-core`; global, regional and re-sequence optimisation with live routes and selectable time limit; undo/redo/reset. |
| **M2 — Shift in motion** (S11–S15) | Playback scrubber and moving trucks; freeze; breakdown; rush orders by map click; mid-shift re-optimisation; scenarios 2 and 3. |
| **M3 — Polish and public** (S16–S22) | Drag-and-drop and zoom/pan in the Gantt; district overlay, buildings, 3D, solo mode, fit-to-route, names; pins; German/English; public-hosting guards and deployment files; OpenAPI; architecture and solver-interface documents. |

---

## 2. Decisions

### 2.1 From the answers

| Q | Answer | Consequence in this plan |
|---|---|---|
| A1 | EN, DE and switchable all ticked | Switchable EN/DE; initial language from the browser (`de*` → German, else English); toggle in the ribbon. OPTITOOL's product terms are **not** used as labels (box left empty); plain German words instead (Appendix F). |
| A2 | Add regional | Mode `regional`: optimise only ticked tours. |
| A3 | Public URL without login | Binary stays login-free; §5.8 guards; deployment files in S20. |
| A4 | VIENNA DISPATCH | Name kept. |
| A5 | Local repo, GitHub later | `$HOME/src/vienna-vrp`, no push (R7). |
| A6 | "your example" | §1.1. |
| A7 | Everything ticked | All built, except the three items overridden by B7, D7, F7 (§2.2). |
| B1 | EU 561/2006 | 45 min break after at most 4.5 h cumulative driving. Evaluator rule + engine-independent break placement (§5.2, §5.4). |
| B2 | Shift window only | No daily-driving or tour-duration cap. |
| B3 | One hard window | As v2. |
| B4 | All mandatory | No drop penalties; unassigned is always shown, never optimised for. |
| B5 | Keep cost model | Fixed + €/km + €/h over the tour. |
| B6 | Empties share capacity | As v2. |
| B7 | README mention only | Multi-compartment is described as an extension (S21), not implemented. |
| B8 | Multi-trip | Route item `Reload`; trips per vehicle (§5.1, §5.2). |
| B9, B10 | Fleet and service time as v2 | Appendix A. |
| C1 | Lock finished, in service, and en-route target | `freeze()` in §5.3. |
| C2 | Rush orders are pickups only | Presets in Appendix A.4; `delivery` is always zero for rush jobs. |
| C3 | Breakdown: remaining stops unassigned, cargo ignored | They become *fresh* deliveries that need a trip starting at a depot (§5.3 K4). |
| C4 | Three presets; order goes to the pool | No auto-insert, no auto-optimise. |
| C5 | No other disruptions | — |
| C6 | Scrubber on top of the Gantt; second pair unticked | Recommended applies: playback is visual only, freezing is an explicit action. |
| D1 | Live routes | SSE event `incumbent` (§5.5). |
| D2 | Time limit selectable | 2 / 5 / 10 / 30 s, default 10 s, for all modes. |
| D3 | Best quality, not reproducible | No fixed seed for interactive solves. |
| D4 | Both engines selectable | Engine select in the ribbon. |
| D5 | From scratch; pins: yes | Optimize rebuilds free tours from scratch; pinned stops stay on their vehicle. |
| D6 | Keep current if not better | Apply rule in §5.5. |
| D7 | None | No explanation feature. |
| D8 | Fixed objective | Unassigned first, then cost. |
| E1–E5 | Defaults | Bake on the build machine, latest OSM, metro bbox, M1-level routing, node graph, no size limit. |
| E6 | + buildings, + district boundaries and numbers | S3 (bake districts), S17. |
| E7 | Generic names, 36 stops | Appendix A. |
| E8 | Generated **and** may contain violations | Generated naive baseline that keeps 2–3 violations. |
| E9, E10 | Postgres with memory fallback; fully offline | As v2. |
| F1 | 1920×1080 | Reference viewport; must not break at 1440×900. |
| F2, F3 | Small inspector; dark only | As v2. |
| F4 | Gantt drag + zoom/pan | S16. |
| F5 | All four map extras | S17. |
| F6 | + CO₂, + cost per stop | Seven KPI tiles. |
| F7 | None | No presentation mode. |
| F8–F12 | Defaults | Draggable break row, linear history, tokens and fixed layout as v2. |
| G1, G2 | Lints and tests as v2 | §3.3, `scripts/check.sh`, Playwright. |
| G3 | App image optional; note "no need to test or check …, just provide" | `Dockerfile` and compose profile are written but **not built or verified**. |
| G4 | None | No access control. Resource guards are still mandatory for a public URL (§2.2). |
| G5 | OpenAPI served by the binary | `GET /api/v1/openapi.json` (S21). |
| G6 | Same harness; may ask at boundaries, run in parallel, push | R1, §6.0. Push stays off until a remote exists. |
| G7 | Report only | No binding performance limits. |
| G8 | + architecture overview, + solver-interface write-up | S21. |

### 2.2 Conflicts in the answers and how they were resolved

| Conflict | Resolution | To reverse |
|---|---|---|
| A7 ticks *multi-compartment scenario*, *explanations*, *presentation mode*; B7, D7, F7 say README only / none / none. | The specific question wins. None of the three is implemented. | Say so at a milestone boundary; each is an additive stage. |
| A3 *public without login* and G4 *none*. | No login, but §5.8 limits (solve queue, session lifetime, rate limit, payload caps). Without them one visitor can stall the demo for everyone. | Limits are environment variables. |
| E8 ticks both *no violations* and *may contain a few*. | Generated baseline with 2–3 violations. | Appendix D target 1. |
| D5 *from scratch* and *pins: yes*. | From scratch for everything free; pins are hard constraints. | — |
| B8 *multi-trip* and C2 *rush = pickups only*. | Reloads serve capacity and consolidation, and re-supply after a breakdown; rush orders never need goods. | — |
| C6 speeds 1× / 5× / 20× / 60×. | Implemented as answered, plus 300× — at 60× a full shift takes ten minutes. | Remove the constant. |

### 2.3 Carried over from v2 unchanged

Code outside the Obsidian vault · assets baked by `cargo xtask bake`, Docker never downloads · OSM parsed in Rust · every OSM node on a kept way is a graph vertex, a path's vertex list is its geometry · snap to the nearest vertex of the profile's largest strongly connected component · no turn restrictions or traffic · Protomaps tiles, style, fonts and sprites only · a plan is only an assignment; everything else is derived by `evaluate()` · the solver trait is synchronous and runs in `spawn_blocking` · all serialized integers are 32-bit · customer names are generic.

---

## 3. Toolchain

### 3.1 Required on the machine
`rustc`/`cargo` stable ≥ 1.85 (edition 2024), Node ≥ 22 + npm, git. Optional: Docker with `docker compose` (PostgreSQL). Missing Rust or Node: install user-level (`rustup`, `fnm`/`nvm`). Anything needing `sudo`: log in `docs/BLOCKERS.md` and use the fallback of the stage that needs it.

### 3.2 Dependencies (checked against crates.io / npm on 2026-11-28)

Rust — use these majors; `cargo add` the newest patch:

| Purpose | Crate | Note |
|---|---|---|
| Solver | `vrp-core = "=1.25.0"` | Latest release (2024-11). Pin exactly. |
| CH routing | `fast_paths = "1.0"` | `FastGraph` implements `Serialize`/`Deserialize`. |
| Nearest neighbour | `rstar = "0.12"` | |
| OSM | `osmpbf = "0.3"` | |
| Baked graph | `postcard = "1"` (feature `use-std`), `zstd = "0.13"` | Not bincode (abandoned upstream). |
| Web | `axum = "0.8"`, `tokio = "1"` (full), `tokio-stream`, `tower-http = "0.6"` (trace, compression-gzip, limit, set-header), `rust-embed = "8"`, `bytes`, `mime_guess` | axum 0.8 paths are `/{id}` and `/{*rest}`. |
| DB | `sqlx = "0.8"` (runtime-tokio, tls-rustls, postgres, uuid, chrono, json, migrate) | Runtime `query`/`query_as` only. No `query!` macros. |
| OpenAPI | `utoipa` (latest) | Document only; no bundled UI (it would download assets). |
| Misc | `serde`, `serde_json`, `thiserror = "2"`, `anyhow`, `tracing`, `tracing-subscriber`, `uuid = "1"` (v4, serde), `chrono`, `rayon`, `ts-rs` (latest), `clap = "4"` (xtask), `ureq = "3"` (xtask downloads), `sha2` | |

Frontend — scaffold with `npm create vite@latest frontend -- --template react-ts` and keep the versions it installs for React, Vite and TypeScript. Add: `maplibre-gl` (6.x), `pmtiles` (4.x), `@protomaps/basemaps` (5.x), `zustand` (5.x), `@dnd-kit/core` (6.x), `@dnd-kit/sortable` (10.x), `tailwindcss` (4.x) with its Vite plugin, `@fontsource-variable/inter`, `@fontsource-variable/jetbrains-mono`, dev: `@playwright/test`. No i18n library (Appendix F describes a 40-line module). Follow each package's README for the installed major (R5).

### 3.3 Lints

`Cargo.toml` (workspace root). Every crate has `[lints] workspace = true`; do **not** repeat `#![deny(...)]` in crates.

```toml
[workspace]
resolver = "3"
members = ["crates/*"]

[workspace.package]
edition = "2024"
version = "0.1.0"

[workspace.lints.rust]
unsafe_code = "forbid"
missing_debug_implementations = "warn"

[workspace.lints.clippy]
all = { level = "deny", priority = -1 }
pedantic = { level = "deny", priority = -1 }
unwrap_used = "deny"
expect_used = "deny"
panic = "deny"
todo = "deny"
unimplemented = "deny"
dbg_macro = "deny"
print_stdout = "deny"
# allowed pedantic lints (answer G1)
module_name_repetitions = "allow"
missing_errors_doc = "allow"
missing_panics_doc = "allow"
must_use_candidate = "allow"
```

`clippy.toml`:

```toml
allow-unwrap-in-tests = true
allow-expect-in-tests = true
allow-panic-in-tests = true
allow-dbg-in-tests = true
allow-print-in-tests = true
```

- Files under `tests/` start with `#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]`.
- `crates/xtask/src/main.rs` starts with `#![allow(clippy::print_stdout)]`.
- Any other `#[allow]` must be item-local and carry a one-line reason comment.
- Zero warnings: `cargo clippy --workspace --all-targets -- -D warnings`.

---

## 4. Repository layout

```text
vienna-vrp/
├── Cargo.toml  clippy.toml  rustfmt.toml  .gitignore  .env.example
├── README.md  NOTICE.md
├── docker-compose.yml  Dockerfile
├── deploy/                            # Caddyfile, nginx.conf, vienna-vrp.service (S20; provided, unverified)
├── scripts/  check.sh  dev.sh  run.sh  smoke.mjs
├── docs/
│   ├── spec/init-v3.md                # copy of this file
│   ├── DECISIONS.md  BLOCKERS.md  PROGRESS.md
│   ├── M1-REPORT.md  M2-REPORT.md  M3-REPORT.md
│   ├── ARCHITECTURE.md  SOLVER-INTERFACE.md        # S21
├── crates/
│   ├── vrp-domain/                    # types, evaluate, constraints, freeze, finisher, VrpSolver, LocalSearchSolver. No I/O.
│   ├── vrp-engine-core/               # vrp-core 1.25.0 adapter
│   ├── vienna-routing/                # Router trait, ChRouter, HaversineRouter, baked format, districts lookup
│   ├── vienna-scenarios/              # three scenarios, baseline generator, rush presets
│   ├── vienna-server/                 # axum app, stores, runs, SSE, tiles, guards, OpenAPI; bin `vienna-vrp`
│   └── xtask/                         # `cargo xtask bake [routing|tiles|districts|all]`, `scenario-report`
├── migrations/0001_init.sql
├── baked/                             # generated; gitignored except .gitkeep
│   ├── vienna_routing.bin.zst  vienna.pmtiles  districts.geojson  manifest.json
│   ├── glyphs/<fontstack>/<range>.pbf
│   └── sprites/dark.json dark.png dark@2x.json dark@2x.png
├── .cache/                            # downloads, tool binaries, reference clones; gitignored
├── artifacts/                         # screenshots; gitignored except m1/ m2/ m3/
└── frontend/
    ├── e2e/
    └── src/
        ├── types/generated/           # ts-rs output, committed
        ├── api/  store/  map/  gantt/  playback/  i18n/  lib/
        └── components/ TopRibbon TourTreePane ViennaMapPane GanttPane Inspector AboutDialog RushPopover
```

Binary name is **`vienna-vrp`** (`cargo run --release -p vienna-server --bin vienna-vrp`).

---

## 5. Contracts

JSON conventions: `snake_case` fields; enums internally tagged with `"type"` (edit operations with `"op"`); times are seconds since local midnight (`06:00` = `21600`); distances in metres; money in EUR (`f64`); points are `{ "lat", "lon" }`; route geometries are `[lon, lat]` pairs.

### 5.1 Domain types (`vrp-domain`)

All types derive `Clone, Debug, Serialize, Deserialize` and `ts_rs::TS` with `#[ts(export)]`.

```rust
pub type Seconds = i32;
pub type Meters = i32;
pub type Cost = f64;

pub struct GeoPoint { pub lat: f64, pub lon: f64 }
pub struct TimeWindow { pub start: Seconds, pub end: Seconds }

#[derive(Copy, PartialEq, Eq, Default)]
pub struct LoadVector { pub weight_kg: i32, pub crates: i32, pub pallets: i32 }

#[derive(Copy, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum Profile { Truck, Van }                       // 18 t box truck, 3.5 t city van

pub struct PerProfile<T> { pub truck: T, pub van: T }
pub struct SnappedPoint { pub node: u32, pub point: GeoPoint, pub offset_m: f64 }

pub struct Location {
    pub requested: GeoPoint,                          // where the pin is drawn
    pub snapped: PerProfile<SnappedPoint>,            // where each profile reaches the road network
}

pub struct Matrix {                                   // [from][to], indices into Problem.locations
    pub durations_s: PerProfile<Vec<Vec<Seconds>>>,
    pub distances_m: PerProfile<Vec<Vec<Meters>>>,
}

pub struct Depot { pub id: String, pub name: String, pub location: u32 }

/// EU 561/2006, simplified: one uninterrupted break after at most `max_continuous_driving`.
pub struct DrivingRules { pub max_continuous_driving: Seconds, pub break_duration: Seconds }   // 16_200, 2_700

pub struct Vehicle {
    pub id: String,                                   // "T1".."T3", "V1".."V3"
    pub label: String,
    pub profile: Profile,
    pub depot_id: String,                             // every trip starts and ends here
    pub shift: TimeWindow,
    pub capacity: LoadVector,
    pub skills: Vec<String>,                          // "tail_lift" | "chilled_2_6c" | "inner_city_permit"
    pub fixed_cost: Cost,                             // once per day if the vehicle is used
    pub cost_per_km: Cost,
    pub cost_per_hour: Cost,
    pub co2_g_per_km: i32,
    pub reload_duration: Seconds,                     // time at the depot between two trips
    pub max_trips: u8,
    pub color_index: u8,                              // 0..=5
}

#[serde(rename_all = "snake_case")]
pub enum JobKind { InnerGastro, Gastro, Hotel, Supermarket, Market, Heuriger, Rush }

#[serde(tag = "type", rename_all = "snake_case")]
pub enum JobOrigin { Scheduled, Rush { injected_at: Seconds, preset: String } }

pub struct Job {
    pub id: String,                                   // "C01".. scheduled, "R01".. rush
    pub customer_name: String,
    pub kind: JobKind,
    pub origin: JobOrigin,
    pub district: u8,                                 // 1..=23; 0 = outside Vienna
    pub location: u32,
    pub time_window: TimeWindow,                      // end = latest service start
    pub service_duration: Seconds,
    pub delivery: LoadVector,                         // unloaded here; loaded at the depot at trip start
    pub pickup_empties: LoadVector,                   // loaded here; unloaded at the depot at trip end
    pub required_skills: Vec<String>,
}

pub struct Problem {
    pub scenario_id: String,
    pub graph_version: String,
    pub rules: DrivingRules,
    pub locations: Vec<Location>,
    pub depots: Vec<Depot>,
    pub matrix: Matrix,
    pub vehicles: Vec<Vehicle>,
    pub jobs: Vec<Job>,
}

// ---- Plan: the only thing users and engines produce ----
#[derive(PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RouteItem { Stop { job_id: String }, Break, Reload }

pub struct RoutePlan { pub vehicle_id: String, pub items: Vec<RouteItem> }
pub struct Plan { pub routes: Vec<RoutePlan>, pub unassigned: Vec<String> }
```

A **trip** is a maximal run of items between the depot departure, `Reload` items and the final return.

Plan invariants — `Plan::validate(&Problem) -> Result<(), DomainError>`:
1. Exactly one `RoutePlan` per vehicle, in `Problem.vehicles` order (possibly empty).
2. Every job id appears exactly once across all `items` and `unassigned`.
3. A `Reload` is never the first item and never adjacent to another `Reload`.
4. Number of trips (`Reload` count + 1, a trailing `Reload` not counted) ≤ `max_trips`.
5. At most two `Break` items per route.

`Plan::normalize(&ShiftState)` removes trailing and duplicate `Reload` items that are not part of a locked prefix. It is applied after every edit and to every engine result.

```rust
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Violation {
    LateArrival { late_by_s: Seconds },
    CapacityExceeded { dimension: String, excess: i32 },   // "weight_kg" | "crates" | "pallets"
    MissingSkill { skill: String },
    ShiftOverrun { by_s: Seconds },
    DrivingLimitExceeded { over_s: Seconds },              // more than 4.5 h driving without a break
}

#[serde(tag = "type", rename_all = "snake_case")]
pub enum ActivityKind { Stop { job_id: String, seq: u32 }, Break, Reload }   // seq: 1-based among the route's stops

pub struct Activity {
    pub kind: ActivityKind,
    pub item_index: u32, pub trip: u8, pub locked: bool,
    pub arrival: Seconds, pub wait: Seconds, pub start: Seconds, pub end: Seconds,
    pub load_after: LoadVector,
    pub drive_since_break_s: Seconds,                      // after arriving here
    pub violations: Vec<Violation>,
}

pub struct Leg {                                           // one per movement, including returns to the depot
    pub from_location: u32, pub to_location: u32, pub trip: u8,
    pub depart: Seconds, pub arrive: Seconds,
    pub distance_m: Meters, pub duration_s: Seconds,
}

pub struct EvaluatedRoute {
    pub vehicle_id: String, pub used: bool, pub disabled_at: Option<Seconds>,
    pub depart: Seconds, pub back: Seconds, pub trips: u8,
    pub distance_m: Meters, pub driving_s: Seconds, pub waiting_s: Seconds,
    pub service_s: Seconds, pub break_s: Seconds, pub reload_s: Seconds,
    pub max_drive_since_break_s: Seconds,
    pub cost: Cost, pub co2_kg: f64,
    pub start_load: LoadVector, pub peak_load: LoadVector,
    pub activities: Vec<Activity>, pub legs: Vec<Leg>,
    pub violations: Vec<Violation>,                        // route-level: first-trip start load, return leg, shift
}

pub struct Kpis {
    pub total_cost: Cost, pub total_distance_m: Meters,
    pub vehicles_used: u32, pub vehicles_available: u32, pub trip_count: u32,
    pub total_wait_s: Seconds, pub violation_count: u32, pub unassigned_count: u32,
    pub stops_assigned: u32, pub co2_kg: f64, pub cost_per_stop: Cost,   // 0.0 when stops_assigned == 0
}

pub struct EvaluatedPlan { pub routes: Vec<EvaluatedRoute>, pub kpis: Kpis }
```

### 5.2 `evaluate(problem, plan, shift) -> EvaluatedPlan` — exact rules

Pure, deterministic, O(items). Also `evaluate_route(problem, vehicle, items, shift) -> EvaluatedRoute`. Notation for one route: vehicle `v`, profile `p`, depot location `d`, rules `R`, locked prefix `P = shift.locked[v]` (empty if absent), freeze time `T = shift.frozen_at`.

1. **Unused.** No `Stop` items → `used = false`, all zeros, no violations.
2. **Trip loads.** Split the items at `Reload`. `trip_load[k]` = sum of `delivery` over the stops of trip `k`.
3. **Departure.** `first` = first stop. `depart = max(v.shift.start, first.time_window.start − dur[p][d][first.location])`. If `T` is set and `P` is empty: `depart = max(depart, T)`. Initialise `t = depart`, `loc = d`, `load = trip_load[0]`, `drive = 0`. Each dimension of `load` above `v.capacity` → route-level `CapacityExceeded`.
4. **Items in order**, index `i`:
   - *Thaw rule:* if `T` is set, `i == P.len()` and `i > 0`: `t = max(t, T)`. The idle time counts as `wait` of the next activity.
   - `Stop(j)`: leg `loc → j.location`; `drive += dur`; `arrival = t + dur`. If `drive > R.max_continuous_driving` and this driving period has not been reported yet → `DrivingLimitExceeded { over_s }` on this activity. `wait = max(0, j.time_window.start − arrival)`; `start = arrival + wait`; if `start > j.time_window.end` → `LateArrival`. `end = start + j.service_duration`. `load = load − j.delivery + j.pickup_empties`; dimensions over capacity → `CapacityExceeded`. Missing skills → `MissingSkill`. Then `t = end`, `loc = j.location`.
   - `Break`: no movement. `arrival = start = t`, `end = t + R.break_duration`, `drive = 0`, `t = end`.
   - `Reload`: if `loc ≠ d`, leg `loc → d` with the same driving check; `arrival = start`; if it is the route's last item `end = start` (the vehicle has simply returned), otherwise `end = start + v.reload_duration`. `load = trip_load[next]` with capacity check on this activity. `t = end`, `loc = d`. A reload does not reset `drive`.
5. **Return.** If `shift.disabled` contains `v`: no return leg, `back = t`, `disabled_at` set, no shift check. Else if the last item is a `Reload`: `back = t`. Else leg `loc → d` (driving check → route-level violation), `back = arrival`. If `back > v.shift.end` → `ShiftOverrun`.
6. **Totals.** `cost = v.fixed_cost + distance_km × v.cost_per_km + ((back − depart) / 3600) × v.cost_per_hour`. `co2_kg = distance_km × v.co2_g_per_km / 1000`. `locked = item_index < P.len()`.
7. **KPIs.** Sums over used routes; `violation_count` = number of `Violation` values anywhere.

Simplifications, stated in the UI's About dialog: a break is taken at a stop, never mid-leg; waiting does not count as a break; the regulation's 15 + 30 min split is not modelled.

`place_breaks(problem, vehicle, items, shift) -> Vec<RouteItem>` — shared by the finisher, the engines and the *Auto breaks* edit:
1. Remove every `Break` at index ≥ `P.len()`.
2. Up to two times: evaluate; find the first `DrivingLimitExceeded`; none → stop. Let `i` be the item index of the activity that reported it (`items.len()` for the return leg). Insert `Break` at index `max(i, P.len())`, i.e. immediately before the leg that crosses the limit. If `i == 0`, stop.

Unit tests (hand-computed on a 5-location synthetic matrix): on time; early arrival waits; late arrival; empties overflow mid-trip although the start load fits; missing skill; shift overrun; departure shifted to avoid waiting at the first stop; unused vehicle costs nothing; two trips — capacity checked per trip, reload time added, fixed cost once; trailing reload has zero duration; driving limit exceeded without break; break resets the counter; `place_breaks` inserts exactly one break at the latest legal position; thaw rule delays the first unlocked activity to `T`; disabled vehicle has no return leg; CO₂ and cost-per-stop totals.

### 5.3 Shift state, constraints, freeze (`vrp-domain`)

```rust
#[derive(Default)]
pub struct ShiftState {
    pub frozen_at: Option<Seconds>,
    pub locked: BTreeMap<String, Vec<RouteItem>>,   // vehicle_id → locked prefix of its route
    pub onboard: BTreeMap<String, String>,          // job_id → vehicle_id: the goods are on that truck
    pub disabled: BTreeMap<String, Seconds>,        // vehicle_id → breakdown time
    pub pinned: BTreeMap<String, String>,           // job_id → vehicle_id (user pin)
}
```

`check_constraints(problem, plan, shift) -> Result<(), ConstraintError>` — applied to every edit and every engine result:

| # | Rule |
|---|---|
| K1 | A route's items start with its locked prefix, unchanged. |
| K2 | A disabled vehicle's route equals its locked prefix. |
| K3 | An *onboard* job is on its vehicle, after the prefix and before the first `Reload` that follows the prefix (it stays in the trip it was loaded for; its position inside that trip is free). |
| K4 | A stop with `delivery ≠ 0` that is neither locked nor onboard is *fresh*: on a vehicle with a non-empty prefix it must come after a `Reload` that lies behind the prefix or ends it. On a vehicle with an empty prefix it may be anywhere. |
| K5 | A pinned job is on its vehicle (any trip). It cannot be unassigned or moved to another vehicle while pinned. |

Pure pickups (`delivery == 0`, e.g. rush orders) are restricted only by K1, K2, K5.

`ConstraintError { rule: String, job_id: Option<String>, vehicle_id: Option<String> }` — the frontend turns `rule` into a sentence.

`freeze(problem, plan, shift, at, breakdown: Option<&str>) -> Result<(Plan, ShiftState), DomainError>`. Requires `at ≥ shift.frozen_at` (if set) and `at` within the fleet's shift span. With `e = evaluate(problem, plan, shift)`, per used vehicle `v`, old prefix length `n0`:

1. **Finished** (`e.back ≤ at`, not the breakdown vehicle): prefix = all items; if the last item is not a `Reload`, append one (to the plan as well).
2. **Not departed** (`e.depart > at`): prefix unchanged.
3. **On the road:** `n` = number of leading items whose activity has `arrival ≤ at`. If `n < len` and (`n == 0` or `activity[n−1].end ≤ at`), the vehicle is driving to item `n`: `n += 1`. Prefix = first `max(n, n0)` items.
4. **Breakdown vehicle `b`:** `n` = number of leading items with `start ≤ at` (no en-route target); prefix = first `max(n, n0)` items. Remaining `Stop`s are appended to `plan.unassigned` in order; remaining `Break`/`Reload` are dropped. `disabled[b] = at`. Remove `b`'s jobs from `onboard` and `pinned`.
5. **Onboard:** for every non-disabled vehicle whose prefix is non-empty and does not end with `Reload`: each unlocked `Stop` before the next `Reload` with `delivery ≠ 0` → `onboard[job] = v`. Existing onboard entries of still-unlocked stops are kept; entries of now-locked stops are removed.
6. `frozen_at = at`.

Tests: one test per case 1–5; freezing twice only grows prefixes; K1–K5 each rejected by a crafted plan; a breakdown's stops are fresh and are refused on an on-road vehicle's current trip but accepted after a `Reload`.

### 5.4 Solver interface and finisher (`vrp-domain`)

```rust
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SolveMode {
    Global,                                            // all enabled vehicles, all unlocked jobs, all unassigned
    Regional { vehicle_ids: Vec<String> },             // only these vehicles, their unlocked jobs, all unassigned
    Resequence { vehicle_ids: Option<Vec<String>> },   // order within each trip only; None = all vehicles
}

pub struct SolverCapabilities {                        // Serialize + TS
    pub global: bool, pub regional: bool, pub resequence: bool,
    pub simultaneous_pickup_delivery: bool, pub multi_dimensional_capacity: bool, pub skills: bool,
    pub pins: bool,          // keeps pinned jobs on their vehicle
    pub mid_shift: bool,     // honours locked prefixes, onboard goods, disabled vehicles
    pub multi_trip: bool,    // creates Reload items itself
    pub eu_breaks: bool,     // places breaks itself
    pub incumbents: bool,    // reports intermediate plans
}

pub struct SolveTask {
    pub problem: Arc<Problem>, pub current: Plan, pub shift: ShiftState,
    pub mode: SolveMode, pub time_limit: Duration,
    pub seed: Option<u64>, pub max_iterations: Option<u64>,   // both set → deterministic, time limit ignored
}

pub struct ProgressTick { pub generation: u32, pub elapsed_ms: u32, pub best_cost: Cost,
                          pub unassigned_count: u32, pub vehicles_used: u32 }
pub struct SolveOutcome { pub plan: Plan, pub generations: u32, pub elapsed_ms: u32 }

pub trait SolveObserver: Send + Sync {
    fn on_progress(&self, tick: ProgressTick) -> std::ops::ControlFlow<()>;   // Break = cancel
    fn on_incumbent(&self, plan: &Plan);                                       // a new best complete plan
}

pub trait VrpSolver: Send + Sync {
    fn name(&self) -> &'static str;                    // "local-search" | "vrp-core"
    fn capabilities(&self) -> SolverCapabilities;
    /// Blocking. Returns within `time_limit + 500 ms`. The returned plan covers all vehicles and jobs.
    fn solve(&self, task: &SolveTask, observer: &dyn SolveObserver) -> Result<SolveOutcome, SolveError>;
}
```

`SolveError`: `Unsupported(Vec<String>)`, `InvalidInput(String)`, `Engine(String)`.

**Required capabilities** of a task: its mode; `mid_shift` if `shift.frozen_at` is set; `pins` if `shift.pinned` is non-empty. Hard requirements — an engine lacking one cannot run the task. `multi_trip`, `eu_breaks` and `incumbents` are *soft*: the finisher or the UI compensates.

**Engine selection** (server): if the requested engine lacks a hard requirement, run `local-search` instead and report `substituted_from` — the UI says e.g. "vrp-core does not support re-sequencing; used local-search". This is the capability negotiation, made visible.

**Scope** of a task: free vehicles `F` = the mode's vehicles minus disabled ones. Free items = unlocked items on `F`'s routes; in `Global`/`Regional` also all unassigned jobs. `check_scope(before, after, task)` verifies that everything outside the scope is identical and, for `Resequence`, that every job stays in the same vehicle and trip.

**Finisher** `finish(task, plan, caps, deadline) -> Plan` — engine-independent, always run by the server after an engine returns:
1. `normalize`.
2. If `!caps.eu_breaks`: `place_breaks` on every free route.
3. If `!caps.multi_trip` and the mode is not `Resequence`: `merge_trips` (below).
4. If the mode is not `Resequence`: each unassigned job is inserted at the cheapest position on a free route that adds no violation and breaks no constraint, including the position "new trip" (`Reload` + job appended). Jobs that fit nowhere stay unassigned.
5. If free routes still have violations, or ≥ 150 ms remain: local-search improvement within the scope until `deadline`.
6. `normalize`.

The server gives the engine 80 % of the time limit when the finisher has work to do (steps 2–3 apply), otherwise 100 %. Afterwards: `Plan::validate`, `check_constraints`, `check_scope`. Any failure → the run fails, the plan is unchanged.

`merge_trips`: repeat until no improvement — for every ordered pair of free vehicles `(a, b)` where `b`'s route has an empty prefix, no pinned jobs, and every skill its stops require is in `a.skills`: candidate `a' = a.items + [Reload] + b.stops`, then `place_breaks`. Accept the pair with the largest saving `cost(a) + cost(b) − cost(a')` among candidates where `a'` has no violations, respects `max_trips`, and the saving is positive.

**`LocalSearchSolver`** (name `local-search`, all capabilities `true`):
- Objective: `total_cost + 10_000 × unassigned_count + 5_000 × violation_count + (late + overrun + over-limit seconds) / 60`.
- `Global`/`Regional`: remove all free items, cheapest insertion of the free jobs (new trips allowed), then improve. `Resequence`: start from `current`.
- Moves: relocate a stop (any free route, any trip, or a new trip); swap two stops; reverse a segment within a trip; remove an empty or unnecessary reload. After each candidate, `place_breaks` on the touched routes, then `evaluate_route` on them only. Every candidate must pass K1–K5 and the scope; `Resequence` allows only within-trip moves.
- First improvement; on a local optimum perturb (relocate 3 random free stops) and continue; keep the best plan; `on_incumbent` on each new best (the server rate-limits), `on_progress` at most every 100 ms.
- With `seed` and `max_iterations`: SplitMix64, no clock access — bit-for-bit reproducible. Used to build scenario 3.

### 5.5 HTTP API (`vienna-server`)

Errors: `{ "error": { "code": "<snake_case>", "message": "…", "detail": … } }` with 400/404/409/422/429/500.

| Method & path | Body → Response | Notes |
|---|---|---|
| `GET /api/v1/health` | → `{ status, graph_version, store, solvers }` | |
| `GET /api/v1/scenarios` | → `[ScenarioInfo]` | three entries |
| `POST /api/v1/sessions` | `{ scenario_id }` → `SessionView` | rate-limited (§5.8) |
| `GET /api/v1/sessions/{id}` | → `SessionView` | 404 if unknown, expired, or built for another `graph_version` |
| `POST /api/v1/sessions/{id}/edit` | `EditRequest` → `PlanState` | 409 `stale_state` / `solve_in_progress`; 422 `constraint_violated` (detail = `ConstraintError`) / `invalid_edit` |
| `POST …/undo` · `/redo` · `/reset` | `{ base_seq }` → `PlanState` | Reset = back to entry 0 as a new entry |
| `POST …/freeze` | `{ base_seq, at, breakdown_vehicle_id? }` → `PlanState` | §5.3 |
| `POST …/inject` | `{ base_seq, preset, lat, lon, at }` → `SessionView` | rush order; problem revision + 1 |
| `POST …/geometries` | `{ legs: [{ profile, from, to }] }` → `{ geometries: [{ profile, from, to, coords }] }` | ≤ 400 legs; simplified to 2 m; `Cache-Control: private, max-age=86400` |
| `POST …/solve` | `{ base_seq, mode, time_limit_ms, solver? }` → 202 `RunInfo` | `time_limit_ms` ∈ {2000, 5000, 10000, 30000} |
| `GET …/runs/{run_id}/events` | SSE | below |
| `POST …/runs/{run_id}/cancel` | → 202 | best-so-far is finished and handled like a completion |
| `GET /api/v1/openapi.json` | OpenAPI 3.1 | S21 |
| `GET /tiles/vienna.pmtiles` | bytes | `Range` → 206 + `Content-Range`; `HEAD`; malformed → 416 |
| `GET /tiles/glyphs/{fontstack}/{file}` | `<range>.pbf` | unknown range of a known fontstack → 200, empty body |
| `GET /tiles/sprites/{file}` · `GET /tiles/districts.geojson` | static | |
| `GET /robots.txt` | `Disallow: /` | |
| fallback | embedded SPA | unknown non-API path → `index.html` |

```rust
pub struct LocalizedText { pub en: String, pub de: String }
pub struct SolverInfo { pub name: String, pub capabilities: SolverCapabilities }
pub struct ScenarioInfo { pub id: String, pub title: LocalizedText, pub description: LocalizedText,
                          pub job_count: u32, pub vehicle_count: u32 }
pub struct ProblemView {                 // Problem without the matrix
    pub scenario_id: String, pub rules: DrivingRules, pub locations: Vec<Location>,
    pub depots: Vec<Depot>, pub vehicles: Vec<Vehicle>, pub jobs: Vec<Job>,
}
pub struct EntryLabel { pub key: String, pub args: BTreeMap<String, String> }   // rendered by the client (Appendix F)
pub struct PlanState {
    pub seq: u32, pub label: EntryLabel, pub can_undo: bool, pub can_redo: bool, pub problem_rev: u32,
    pub plan: Plan, pub shift: ShiftState, pub evaluated: EvaluatedPlan, pub baseline_kpis: Kpis,
}
pub struct RunInfo { pub run_id: Uuid, pub solver: String, pub substituted_from: Option<String>,
                     pub mode: SolveMode, pub time_limit_ms: u32, pub queue_position: u32 }
pub struct Limits { pub time_limits_ms: Vec<u32>, pub default_time_limit_ms: u32, pub max_injected: u32 }
pub struct SessionView {
    pub session_id: Uuid, pub scenario: ScenarioInfo, pub problem: ProblemView, pub state: PlanState,
    pub initial_clock: Seconds, pub active_run: Option<RunInfo>, pub solvers: Vec<SolverInfo>, pub limits: Limits,
}

pub struct ItemRef { pub vehicle_id: Option<String>, pub index: u32 }   // None = index into `unassigned`
#[serde(tag = "op", rename_all = "snake_case")]
pub enum EditOp {
    MoveItem { from: ItemRef, to_vehicle_id: Option<String>, to_index: u32, to_new_trip: bool },
    InsertBreak { vehicle_id: String, index: u32 },
    InsertReload { vehicle_id: String, index: u32 },
    RemoveItem { vehicle_id: String, index: u32 },      // Break or Reload only
    AutoBreaks { vehicle_id: String },
    Pin { job_id: String },                             // to the vehicle it is on; 422 if unassigned
    Unpin { job_id: String },
}
pub struct EditRequest { pub base_seq: u32, pub op: EditOp }
```

**`base_seq`** must equal the session's current `seq`, otherwise 409 `stale_state`.

**`MoveItem`.** (1) Remove the item at `from`. (2) `to_vehicle_id == None`: a stop is appended to `unassigned` (a `Break`/`Reload` cannot go there). (3) `to_new_trip`: append `Reload` and the item to the end of the target route; `to_index` ignored. (4) Otherwise insert at `to_index`, counted **after** the removal, clamped to the route length. (5) `Break` and `Reload` move only within their own route. Then: `normalize` → `validate` → `check_constraints` → `evaluate` → new history entry → `PlanState`. Edits never place breaks on their own; the user sees `DrivingLimitExceeded` and can press *Auto breaks*.

**History.** Entries `seq = 0, 1, 2 …` and a cursor. A new entry deletes all entries above the cursor. Each entry stores plan, shift state and problem revision, so undo also reverts a freeze or an injection. At most 200 entries; beyond that the oldest non-baseline entries are dropped.

**Inject.** Validate the preset (Appendix A.4); snap per profile — outside the bbox or `offset_m > 300` → 422 `not_routable`; append the location; extend the matrix by one row and column per profile; district by point-in-polygon (`0` outside); new job `R<nn>` with `origin: Rush`, `time_window = [at, min(at + 3 h, latest shift end − 30 min)]`; append to `unassigned`; store as problem revision + 1. More than `max_injected` rush jobs → 422 `inject_limit`.

**Solve lifecycle.** One run per session; runs wait in a global FIFO queue for a solve slot (§5.8). SSE replays on subscribe: every tick so far and the latest incumbent. Events:
- `queued` `{ position }` · `started` `{ solver, substituted_from }`
- `progress` — `ProgressTick`, at most every 150 ms
- `incumbent` — `{ plan, evaluated }`, at most every 400 ms; the server applies only `place_breaks` before evaluating
- `completed` — `{ applied, reason: "improved" | "not_better", state: PlanState }`
- `failed` — error object

**Apply rule.** After the finisher and the checks: apply iff `(violation_count, unassigned_count, total_cost)` is lexicographically ≤ the current plan's. Otherwise keep the current plan, `applied: false`.

**Geometry.** `PlanState` carries no geometry. The client keeps a cache keyed `profile:from:to`, requests missing legs through `…/geometries`, and draws a straight line until a leg's geometry arrives. The server caches simplified geometries per `(profile, from_node, to_node)`.

gzip for `/api/*` JSON only — never `/tiles/*`, never SSE.

### 5.6 Routing interface (`vienna-routing`)

```rust
pub struct RoutePath { pub duration_s: Seconds, pub distance_m: Meters, pub geometry: Vec<[f64; 2]> }  // [lon, lat]

pub trait Router: Send + Sync {
    fn graph_version(&self) -> &str;
    fn snap(&self, p: GeoPoint, profile: Profile) -> Result<SnappedPoint, RoutingError>;
    fn route(&self, from: u32, to: u32, profile: Profile) -> Result<RoutePath, RoutingError>;
    fn matrix(&self, locations: &[Location]) -> Result<Matrix, RoutingError>;   // rayon; one calculator per thread
}
```

- `ChRouter`: baked graph (§6 S2). No path between two snapped nodes is an error, never a sentinel value.
- `HaversineRouter`: great-circle distance × 1.35, 28 km/h (truck) / 34 km/h (van), geometry = two points, `graph_version = "haversine"`. Used in unit tests and as the degraded fallback.

Baked file `vienna_routing.bin.zst` = zstd(postcard(`BakedNetwork`)):

```rust
pub struct BakedNetwork {
    pub format: u32,                    // 1
    pub graph_version: String,          // "<osm-timestamp>-<first 12 hex of sha256 over the sorted edge list>"
    pub bbox: [f64; 4],                 // min_lon, min_lat, max_lon, max_lat
    pub nodes: Vec<(i32, i32)>,         // (lat, lon) × 1e6, index = vertex id
    pub truck: BakedProfile, pub van: BakedProfile,
}
pub struct BakedProfile { pub graph: fast_paths::FastGraph, pub in_scc: Vec<bool> }
```

**Districts** (`vienna-routing::districts`): `baked/districts.geojson` holds 23 polygons with a numeric property `district` (1–23) and `name`. `fn district_of(p: GeoPoint) -> u8` does a bounding-box test and ray casting over the outer rings; `0` when no polygon contains the point or the file is missing.

### 5.7 Persistence

`trait Store` (async) with `PgStore` and `MemStore`: `create_session`, `get_session` (touches `last_seen_at`), `append_entry` (truncates above the cursor), `set_cursor`, `get_entry`, `put_problem_rev`, `get_problem_rev`, `insert_run`, `finish_run`, `delete_expired(ttl)`, `delete_other_graph_versions`, `count_sessions`. Postgres: `sqlx::migrate!("../../migrations")` at startup (path relative to `crates/vienna-server`). UUIDs generated in Rust; no extensions.

```sql
CREATE TABLE sessions (
    id            UUID PRIMARY KEY,
    scenario_id   TEXT NOT NULL,
    graph_version TEXT NOT NULL,
    cursor        INTEGER NOT NULL DEFAULT 0,
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    last_seen_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX sessions_last_seen ON sessions (last_seen_at);

CREATE TABLE session_problems (
    session_id UUID NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    rev        INTEGER NOT NULL,
    problem    JSONB NOT NULL,
    PRIMARY KEY (session_id, rev)
);

CREATE TABLE plan_entries (
    session_id  UUID NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    seq         INTEGER NOT NULL,
    label       JSONB NOT NULL,
    origin      TEXT NOT NULL CHECK (origin IN ('baseline','manual','solver','reset','freeze','inject')),
    problem_rev INTEGER NOT NULL,
    plan        JSONB NOT NULL,
    shift       JSONB NOT NULL,
    kpis        JSONB NOT NULL,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (session_id, seq)
);

CREATE TABLE optimization_runs (
    id               UUID PRIMARY KEY,
    session_id       UUID NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    solver           TEXT NOT NULL,
    substituted_from TEXT,
    mode             JSONB NOT NULL,
    status           TEXT NOT NULL CHECK (status IN ('queued','running','completed','failed')),
    time_limit_ms    INTEGER NOT NULL,
    generations      INTEGER,
    initial_cost     DOUBLE PRECISION NOT NULL,
    final_cost       DOUBLE PRECISION,
    applied          BOOLEAN,
    result_seq       INTEGER,
    convergence      JSONB,
    started_at       TIMESTAMPTZ NOT NULL DEFAULT now(),
    finished_at      TIMESTAMPTZ
);
```

Scenarios are not in the database; they are built in memory at startup. The baseline KPIs of a session are those of entry 0.

### 5.8 Guards for public hosting

No login, no cookies, no tracking. All limits are environment variables with these defaults:

| Variable | Default | Effect |
|---|---|---|
| `BIND_ADDR` | `127.0.0.1:8080` | A reverse proxy terminates TLS (S20). |
| `DATABASE_URL` | unset → memory store | |
| `MAX_CONCURRENT_SOLVES` | `max(1, cores / 2)` | Solve slots; further runs queue FIFO. Queue longer than 8 → 429 `busy`. |
| `SOLVER_THREADS` | `2` | Threads one engine run may use *(verify how to set this for vrp-core)*. |
| `MAX_SESSIONS` | `500` | Above it, session creation → 429. |
| `SESSION_TTL_HOURS` | `24` | A sweeper task deletes idle sessions every 10 minutes. |
| `RATE_SESSIONS_PER_MIN` | `10` per client IP | In-memory token bucket. |
| `TRUST_PROXY` | `0` | `1` → client IP from the last `X-Forwarded-For` hop. |
| `AUTHOR_NAME`, `AUTHOR_URL`, `IMPRINT_URL` | unset | Shown in the About dialog / footer when set. |

Always on: request bodies ≤ 64 KB; history ≤ 200 entries; ≤ 12 rush orders per session; time limits only from the fixed list; headers `X-Content-Type-Options: nosniff`, `Referrer-Policy: no-referrer`, and a Content-Security-Policy restricted to `'self'` (plus `blob:` for workers and images, `data:` for images, inline styles) — verify the map still renders under it; `<meta name="robots" content="noindex">`; client IPs are kept in memory for rate limiting only and never logged.

---

## 6. Stages

Each stage: **Goal → Do → Exit check → Fallback**.

### 6.0 Milestones and parallel lanes

| Milestone | Stages | Ends with |
|---|---|---|
| M1 — Core | S0–S10 | `docs/M1-REPORT.md`, stop (R1) |
| M2 — Shift in motion | S11–S15 | `docs/M2-REPORT.md`, stop |
| M3 — Polish and public | S16–S22 | `docs/M3-REPORT.md`, stop |

Lanes that may run in parallel (one agent per lane, one lane per directory set):

| Phase | Lane | Stages | Owns |
|---|---|---|---|
| M1-a | A | S2, S3 | `crates/xtask`, `crates/vienna-routing`, `baked/` |
| M1-a | B | S1, S4 | `crates/vrp-domain`, `crates/vienna-scenarios` |
| join | — | S5 | `crates/vienna-server`, `migrations/` |
| M1-b | C | S6, S7, S8 | `frontend/` |
| M1-b | D | S9 | `crates/vrp-engine-core` |
| join | — | S10 | everything |
| M2 | E | S11 | `frontend/src/playback`, Gantt playhead |
| M2 | F | S12, S13, S14 (backend parts) | Rust crates |
| join | — | S12–S14 frontend parts, S15 | |
| M3 | G | S16, S17, S18 | `frontend/` (distinct components) |
| M3 | H | S20 (server part), S21 | `crates/vienna-server`, `docs/`, `deploy/` |
| join | — | S19 (touches every component — after G), S22 | |

S0 is always first and single. Lane B uses `HaversineRouter` until lane A delivers the baked graph; lane C uses the server from S5. Without parallel agents, run the stages in numeric order.

### S0 — Preflight and skeleton

**Do**
1. Create `$HOME/src/vienna-vrp` (if it exists and is non-empty, use `$HOME/src/vienna-vrp-<n>`), `git init`, copy this file to `docs/spec/init-v3.md`.
2. Record tool versions (`rustc`, `cargo`, `node`, `npm`, `docker compose`, `git`) in `docs/PROGRESS.md`. Install missing Rust/Node user-level.
3. Probe with HTTP HEAD and record: `crates.io`, `registry.npmjs.org`, `download.geofabrik.de`, `build.protomaps.com`, `github.com`, `data.wien.gv.at`.
4. Workspace of §4: root `Cargo.toml` and `clippy.toml` from §3.3; six crates, each with `[lints] workspace = true` and a trivial body; `.cargo/config.toml` alias `xtask = "run --release -p xtask --"`.
5. Scaffold `frontend/` (§3.2). `tsconfig`: `strict`, `noUncheckedIndexedAccess`. npm scripts: `dev`, `build`, `typecheck` (`tsc --noEmit`), `e2e`.
6. `crates/vienna-server/build.rs`: create `frontend/dist/` and `baked/` if missing; emit `cargo:rerun-if-changed` for both.
7. `.gitignore`: `target/ node_modules/ frontend/dist/ baked/* !baked/.gitkeep .cache/ artifacts/* !artifacts/m1/ !artifacts/m2/ !artifacts/m3/ .env`.
8. `scripts/check.sh` (stops at the first failure): `cargo fmt --all -- --check` → `cargo clippy --workspace --all-targets -- -D warnings` → `cargo test --workspace` → regenerate TS types and `git diff --exit-code frontend/src/types/generated` → `(cd frontend && npm run typecheck && npm run build)`.
9. Create `docs/DECISIONS.md`, `docs/BLOCKERS.md`, `docs/PROGRESS.md`.
10. Shallow-clone `https://github.com/reinterpretcat/vrp` at tag `v1.25.0` into `.cache/ref/vrp` (read-only reference for S9 and S14).

**Exit check:** `scripts/check.sh` passes on the skeleton.
**Fallback:** none — toolchain problems are solved here. Unreachable hosts: note which later fallback applies (S2, S3, S9) and continue.

### S1 — Domain model, evaluator, constraints

**Do**
1. §5.1 types, `Plan::validate`, `Plan::normalize`.
2. §5.2 `evaluate`, `evaluate_route`, `place_breaks`.
3. §5.3 `ShiftState`, `check_constraints`, `freeze`.
4. §5.4 types and traits (no engine yet), `check_scope`.
5. ts-rs export of every API-visible type into `frontend/src/types/generated/`. Verify 32-bit integers become `number`.
6. Unit tests listed in §5.2 and §5.3, plus `validate`/`normalize` tests (duplicate job, missing job, leading reload, adjacent reloads, too many trips, three breaks, trailing reload removed unless locked).
7. Property test without new dependencies: 300 random valid plans (SplitMix64) on a random 12-location problem with random reloads and breaks → `evaluate` never panics; KPI totals equal the sums over routes; `place_breaks` is idempotent (applying it twice changes nothing) and never touches a locked prefix.

**Exit check:** `scripts/check.sh` green; `cargo test -p vrp-domain` shows ≥ 40 tests.
**Fallback:** none (pure code).

### S2 — Routing graph bake and router

**Do — `cargo xtask bake routing`**
1. Download `https://download.geofabrik.de/europe/austria-latest.osm.pbf` to `.cache/osm/` (skip if present and younger than 14 days; write to a temp name and rename). Record `Last-Modified` as the OSM timestamp.
2. Read with `osmpbf` (R5 for the API). Keep ways whose `highway` is one of: `motorway, motorway_link, trunk, trunk_link, primary, primary_link, secondary, secondary_link, tertiary, tertiary_link, unclassified, residential, living_street, pedestrian`. Drop ways with `access`, `vehicle` or `motor_vehicle` in `{no, private}` and ways with `area=yes`.
3. Keep only nodes inside the bbox `16.17,48.10,16.59,48.33` (min_lon, min_lat, max_lon, max_lat). Split each way into maximal runs of consecutive in-bbox nodes; every consecutive node pair in a run is one segment.
4. Vertex ids: all nodes that occur in a segment, sorted by OSM id, numbered `0..n`.
5. Direction: both ways unless `oneway ∈ {yes, true, 1}`, `junction=roundabout` or `highway=motorway` (forward only), or `oneway ∈ {-1, reverse}` (backward only).
6. Per-profile admissibility and speed (Appendix B). Segment weight = `max(1, round(length_m / speed_mps × 1000))` milliseconds, length by haversine. A segment not admissible for a profile is absent from that profile's graph.
7. Per profile: largest strongly connected component (iterative algorithm — no recursion on a graph this size) → `in_scc`. Drop edges with an endpoint outside it.
8. Per profile: `fast_paths::InputGraph` → `add_edge` → `freeze` → `prepare` → `FastGraph` *(verify names)*.
9. Write `baked/vienna_routing.bin.zst` (zstd level 19) and add to `baked/manifest.json`: source URL, OSM timestamp, bbox, vertex and edge counts, SCC sizes, file size, sha256, `graph_version`, bake duration.
10. Self-test inside xtask: 500 random SCC vertex pairs per profile → a path exists, weight > 0, first/last vertex match.

**Do — `vienna-routing`**
11. `ChRouter::from_bytes(&[u8])`: zstd-decode, postcard-decode, bulk-load one `rstar::RTree` per profile over SCC vertices (project lon by `cos(48.2°)` so distances are isotropic). Wrap shared state in `Arc`.
12. `snap`: nearest SCC vertex; `offset_m` by haversine.
13. `route`: `fast_paths` path calculator, one per thread per profile; `duration_s` = weight / 1000 rounded; `geometry` = vertex coordinates in order; `distance_m` = sum of haversine over consecutive vertices.
14. `matrix`: all ordered pairs per profile in parallel; diagonal 0.
15. `HaversineRouter` as in §5.6.
16. Tests: `HaversineRouter` unit tests always run. `ChRouter` tests run only if the baked file exists (otherwise print `SKIPPED: no baked graph`): Stephansplatz (48.2085, 16.3731) → Seestadt (48.2250, 16.5080), van: 9 km ≤ distance ≤ 20 km and 12 min ≤ duration ≤ 45 min; truck ≥ van duration; matrix for 10 points is finite and A→B ≠ B→A somewhere.

**Exit check:** `cargo xtask bake routing` succeeds; manifest written; `cargo test -p vienna-routing` green with the ChRouter tests **not** skipped; record bake time, file size, startup load time, mean query time. *Expected:* 150–400 k vertices, file 10–40 MB, load < 1.5 s, route query < 1 ms.
**Fallbacks (in order):**
(a) Geofabrik unreachable → try `https://download.bbbike.org/osm/bbbike/Wien/Wien.osm.pbf` (HEAD first; same pipeline).
(b) CH preparation exceeds 20 minutes → remove `residential` and `living_street` ways shorter than 30 m that are dead ends, or shrink the bbox to `16.18,48.12,16.58,48.32`; log which.
(c) No OSM data obtainable → continue with `HaversineRouter` only; M1 is then *degraded* (straight-line routes). Log in `docs/BLOCKERS.md`.

### S3 — Basemap bake

**Do — `cargo xtask bake tiles`**
1. `pmtiles` CLI: query `https://api.github.com/repos/protomaps/go-pmtiles/releases/latest`, download the Linux tarball matching the CPU architecture to `.cache/bin/`.
2. Find the newest daily build: probe `https://build.protomaps.com/<YYYYMMDD>.pmtiles` from today backwards up to 10 days (HEAD or 1-byte range); take the first success.
3. `pmtiles extract <url> baked/vienna.pmtiles --bbox=16.17,48.10,16.59,48.33 --maxzoom=15`.
4. Validate: file starts with ASCII `PMTiles` followed by byte `3`; `pmtiles show` succeeds; 3 MB ≤ size ≤ 200 MB.
5. Assets: download `https://github.com/protomaps/basemaps-assets/archive/refs/heads/main.zip` to `.cache/`. Copy `sprites/v4/dark*` → `baked/sprites/`. Determine the fontstacks the generated style uses (run a small Node script in `frontend/` that calls `layers("protomaps", namedFlavor("dark"), { lang: "de" })` and prints the distinct `text-font` values) and copy those `fonts/<fontstack>/` folders → `baked/glyphs/`. If glyphs exceed 25 MB, keep only ranges below 1024 and 7680–8447.
6. Append to `baked/manifest.json`: build date, CLI version, bbox, zoom range, sizes, sha256, fontstack list.

**Exit check:** `baked/vienna.pmtiles`, `baked/glyphs/*/0-255.pbf`, `baked/sprites/dark.json` exist and validate; manifest updated. *Expected:* pmtiles 15–80 MB.
**Fallbacks:** (a) No build found in 10 days or extract fails → retry once with `--maxzoom=14`. (b) Still failing → skip the basemap: the map shows a plain `#060911` background with routes and pins only; M1 is *degraded*; log it. (c) Asset zip unreachable → no labels/icons: drop symbol layers from the style; log it.

**S3 addition — district polygons (`cargo xtask bake districts`)**
7. Download the 23 district polygons of Vienna as GeoJSON from the city's open-data WFS: endpoint `https://data.wien.gv.at/daten/geo`, parameters `service=WFS&version=1.1.0&request=GetFeature&typeName=ogdwien:BEZIRKSGRENZEOGD&srsName=EPSG:4326&outputFormat=json` *(verify the layer name through `request=GetCapabilities`; licence CC BY 4.0)*.
8. Normalise to `baked/districts.geojson`: one feature per district, properties `district` (1–23) and `name`, coordinates rounded to 6 decimals, rings simplified to 5 m. Add source and licence to the manifest and to `NOTICE.md` ("Datenquelle: Stadt Wien – data.wien.gv.at").
9. Test in `vienna-routing`: Stephansplatz → 1, Seestadt → 22, Grinzing → 19, a point in Schwechat → 0.

**Fallbacks for districts:** (a) WFS unreachable → assemble the polygons from the OSM extract (relations with `boundary=administrative`, `admin_level=9` inside Vienna). (b) Neither works → no `districts.geojson`; `district_of` returns 0, rush orders show "–", and S17's overlay uses the basemap's boundary lines plus numbers at hand-placed centroids. Log it.

### S4 — Scenario 1, baseline, built-in engine, finisher

**Do**
1. `vienna-scenarios`: `fn build_all(router: &dyn Router) -> Result<Vec<Scenario>, ScenarioError>`; `Scenario { info: ScenarioInfo, problem, baseline: Plan, shift: ShiftState, initial_clock: Seconds }`. In this stage only `vienna-morning-wave` (Appendix A.1). Locations: depots first, then customers. Snap every location per profile; `offset_m > 400` → fail naming the id (fix the anchor, log it).
2. Demands from the kind templates with SplitMix64, seed `20261128`, in job-id order.
3. `LocalSearchSolver`, `finish`, `merge_trips` as specified in §5.4.
4. Baseline ("naive dispatcher", deterministic): sort jobs by `(time_window.start, id)`; deal them round-robin to skill-compatible vehicles; order each tour by `(time_window.start, id)`; single trip per vehicle; `place_breaks`. Then repair only while `violation_count > 3`: take the first violating stop and move it to the position with the largest violation reduction, ties by smallest cost increase. If the result has fewer than 2 violations, move the stop with the earliest window end to the end of its tour until it has 2. **Do not improve beyond that.**
5. Calibrate ◇ values of Appendix A until the targets of Appendix D hold; log final values.
6. `cargo xtask scenario-report`: prints, per scenario and engine, KPIs of baseline and of a 10 s global solve.
7. Tests (with `ChRouter` when baked, else `HaversineRouter` with the calibration targets marked "not verified"): baseline valid, 6 vehicles, 2–3 violations, 0 unassigned; local-search global 5 s → 0 violations, 0 unassigned, cost ≤ 0.90 × baseline; regional on two vehicles leaves the other four routes identical; re-sequence keeps every job in its vehicle and trip; a pinned job stays on its vehicle; deterministic mode gives identical plans for identical seeds; `merge_trips` reduces the vehicle count on a crafted two-van case and never produces a violation.

**Exit check:** `cargo test -p vienna-scenarios -p vrp-domain` green; `scenario-report` output pasted into `docs/PROGRESS.md`.
**Fallback:** targets of Appendix D unreachable after R4 → relax in this order and log: widen all time windows by 30 min; reduce supermarket/market pallets by 1; accept the weaker target stated in Appendix D.

### S5 — Server

**Do**
1. Config from the environment (§5.8).
2. Assets: `rust-embed` for `baked/` and `frontend/dist/`. Load `vienna_routing.bin.zst`, `vienna.pmtiles`, `districts.geojson` once at startup. Missing routing file → `HaversineRouter` + warning. Missing pmtiles → `/tiles/vienna.pmtiles` returns 404 + warning.
3. Startup: tracing → router → scenarios → store (Postgres with migrations, or memory) → delete sessions of other graph versions → start the sweeper → serve. One log line with graph version, store, engines, load times.
4. All endpoints of §5.5 except `freeze`, `inject` (S12, S13) and `openapi.json` (S21) — these return 501 until then. axum 0.8 route syntax. Range handler: `bytes=a-b`, `bytes=a-`, `bytes=-n`. Export the §5.5 view types with ts-rs (`Uuid` as `string`).
5. Engine registry: `local-search` now; `vrp-core` from S9. Engine selection and substitution as in §5.4.
6. Run manager: per-session active run; global queue with `MAX_CONCURRENT_SOLVES` slots; the observer buffers ticks, keeps the latest incumbent, feeds a broadcast channel, and answers `Break` after cancel. The engine runs in `spawn_blocking`; then finisher, checks, apply rule (§5.4, §5.5).
7. Geometry endpoint with Douglas–Peucker simplification (2 m) and the cache of §5.5.
8. `docker-compose.yml`: service `db` = `postgres:17-alpine`, user/password/db `vienna`, host port `54329`, healthcheck. `.env.example` with the matching `DATABASE_URL`.
9. Integration tests (router `HaversineRouter`, store `MemStore`, through `tower::ServiceExt::oneshot`): create session; each `EditOp` including `to_new_trip`; stale `base_seq` → 409; break moved to another vehicle → 422; pinned job moved → 422 `constraint_violated`; undo/redo/reset with truncation; solve global → SSE has `started`, ≥ 1 `progress`, ≥ 1 `incumbent`, exactly one `completed`; regional; re-sequence requested on an engine without it → substitution reported; edit during solve → 409; cancel; queue: with one slot a second session's run reports `queued`; geometries; range requests; glyph fallback; unknown path → `index.html`.
10. `PgStore` tests only when `DATABASE_URL` is reachable; else `SKIPPED: no database`.
11. `scripts/smoke.mjs` against a running server: health, create session, one move, undo, solve 2 s, read SSE to `completed`, assert `violation_count == 0`.

**Exit check:** `scripts/check.sh` green; `docker compose up -d db`, server with `DATABASE_URL`, `node scripts/smoke.mjs` passes; after a server restart `GET /sessions/{id}` still works.
**Fallback:** Docker/Postgres unavailable → verify with the memory store; log it.

### S6 — Frontend 1: shell and map

**Do**
1. Layout: `html, body, #root { height: 100%; overflow: hidden }`. Grid: rows `56px 1fr`, columns `380px 1fr`; right column rows `58fr 42fr` (map / Gantt). Reference 1920×1080; must not break at 1440×900. Tokens of Appendix C as CSS variables. Fonts from the `@fontsource-variable/*` packages.
2. Typed API client; zustand store: `session`, `state: PlanState`, `preview` (incumbent), `hover`, `selected`, `run`, `geometry` cache, `ui` (language, toggles).
3. Session bootstrap: `localStorage["vienna.session"]` → `GET`; on 404 or absence → `POST /sessions { scenario_id: "vienna-morning-wave" }`.
4. Geometry cache: after every new `state` or `preview`, collect leg keys `profile:from:to`, request the missing ones in one `…/geometries` call, store them. A leg without geometry is drawn as a straight line.
5. Map: register the pmtiles protocol; style in `src/map/style.ts` — source `protomaps` (`"pmtiles://" + location.origin + "/tiles/vienna.pmtiles"`, attribution `© OpenStreetMap contributors · Protomaps`), `glyphs` and `sprite` from `/tiles/…`, layers = `layers("protomaps", flavor, { lang })` without POI layers, `flavor` = the package's dark flavor with Appendix C overrides (inspect the package's `Flavor` type). Center `[16.3738, 48.2082]`, zoom 11.3, `minZoom` 9.5, `maxZoom` 17, `maxBounds` = bbox + 0.05°, attribution control visible. Rotation and pitch stay off until S17.
6. Overlay sources (`setData`; never recreate the map): `routes` (one feature per leg: `vehicle_id`, `color`, `trip`), `stops` (`job_id`, `vehicle_id`, `seq`, `color`, `violated`, `locked`, `kind`), `depots`.
7. Overlay layers: route casing (6 px, `#060911`), route line (3 px, vehicle colour; second and later trips dashed), direction arrows (SDF arrow image from a canvas, spacing ~90 px), depot diamonds, stop circles (r = 9) with the sequence number (baked fontstack), red halo for violated stops, grey circles for unassigned jobs. Hover/selection via feature-state.
8. Vite dev proxy: `/api` and `/tiles` → `http://127.0.0.1:8080`. With `?e2e=1` expose `window.__vienna = { map, store }`.
9. Playwright (Chromium, 1920×1080, software WebGL — Appendix E): `e2e/s6-map.spec.ts` waits for the map to be loaded and idle, asserts the `routes` source has as many features as the plan has legs, ≥ 1 rendered basemap road feature (skipped if S3 fell back), no console errors, no request to a host other than `127.0.0.1`; writes `artifacts/s6-map.png`.

**Exit check:** the spec passes; inspect the screenshot (if the harness can view images) and fix: blank or light map, routes not following streets, unreadable labels, overlapping panes.
**Fallback:** headless WebGL unavailable → keep DOM assertions, skip rendered-feature assertion and screenshots; log it.

### S7 — Frontend 2: tree, drag-and-drop, Gantt, KPIs

**Do**
1. `TopRibbon`: brand; scenario select (one entry until S15); seven KPI tiles — Cost (€), Distance (km), Vehicles (used/available, with trip count as a sub-label), Idle wait (min), Breaches (red when > 0), CO₂ (kg), Cost per stop (€) — each with a delta badge against `baseline_kpis` (green better, amber worse, hidden when equal); `Unassigned n` badge; engine select; time-limit segmented control (from `limits`); buttons Optimize, Optimize selected (enabled when ≥ 1 tour is ticked), Re-sequence, Undo, Redo, Reset. Shortcuts Ctrl+Z, Ctrl+Shift+Z.
2. `TourTreePane` (scrolls internally): one collapsible card per vehicle — tick box (regional selection), colour bar, label, profile, depot, skill chips, bars for peak weight % and peak crates %, pallets `x/y`, driving meter `2:48 / 4:30` (max continuous driving against the limit, amber above 90 %), `depart–back`, trips, cost. Unused vehicles dimmed. Rows:
   - stop: sequence number, name, postal code (`1000 + district × 10`; `–` for district 0), window, planned service start, load badges (`−18 cr` delivered, `+12 cr` empties), violation pills (`+14 m late`, `+240 kg`, `no tail_lift`, `drive +12 m`);
   - break: `Break 45 min · 10:42`, with a remove button;
   - reload: `Reload at depot · 20 min · 09:55`, a visible trip separator, with a remove button.
   Card footer: drop zone *New trip*, buttons *Add break* (`AutoBreaks`). Collapsible *Unassigned* pool at the bottom.
3. Drag-and-drop with `@dnd-kit` (multi-container sortable): stops within a tour, across tours, to and from *Unassigned*, onto *New trip* (`to_new_trip`); breaks and reloads only within their tour. On drop: compute `to_index` **after removal**, `POST …/edit`, replace `state`; on 4xx revert and show the reason as a toast. Dropped row at 60 % opacity until the response. Disabled while a run is active.
4. `GanttPane` (inline SVG): x-domain = earliest `shift.start` … latest `shift.end`; gridlines every 30 min with `HH:MM`; one lane per vehicle. Per lane: off-shift shading; driving = thin bar; service = tall rounded block with the sequence number; waiting = hatched grey; break = blue block; reload = depot-coloured block with a trip divider; violated block = red outline + pill. Hover tooltip; hovered or selected stop shows its time-window bracket. Read-only in this stage. Build the x-scale as a store value (`[t0, t1]`) so S11 and S16 can share it.
5. `Inspector` (fixed 132 px at the bottom of the left pane): selected stop — name, window, arrival/wait/start/end, load after, driving since break, violations in words; selected vehicle — route totals.
6. Cross-highlighting through `hover` and `selected`. Clicking a stop pans the map only if the stop is outside the viewport.
7. `e2e/s7-edit.spec.ts`: 36 stop rows; pointer drag of the first stop of `T1` to index 2 of `T2`; move an `inner_gastro` stop onto `T1` → pill `no inner_city_permit`, Breaches rises, Gantt block and map halo marked; drop a stop on *New trip* of `V1` → reload row appears, trips = 2; Undo ×n; Redo; Reset → KPIs equal baseline. Screenshots `artifacts/s7-*.png`.

**Exit check:** spec passes; `scripts/check.sh` green; screenshots reviewed.
**Fallback:** pointer drag flaky in Playwright → keep one drag as a non-failing step, drive the rest through the API plus UI assertions; log it.

### S8 — Frontend 3: solving, live routes

**Do**
1. Optimize / Optimize selected / Re-sequence → `POST …/solve` with the chosen time limit and engine → `EventSource`.
2. While running: `queued` shows "Waiting for a free solver slot (n)"; sparkline (160×32, x = `elapsed_ms`, y = `best_cost` normalised), `Gen 1,420 · 1.8 s`, time-limit progress bar, Stop button; all edit controls disabled.
3. `incumbent` → set `preview`: map, Gantt and tree render the preview (tree at 70 % opacity, KPI tiles show preview values in a muted colour). Route lines cross-fade over 150 ms. Missing geometries are fetched as in S6.4.
4. Re-sequence is sent with the first engine that has the `resequence` capability (no toast). For Optimize and Optimize selected the chosen engine is sent; `started` with `substituted_from` → toast naming both engines and the missing capability.
5. `completed` → clear `preview`, set `state`; toast `Applied · cost −18.4 % · vehicles 6 → 4 · CO₂ −21 %` or `Kept current plan — result was not better`. KPI numbers tween for 200 ms; `tabular-nums` everywhere.
6. On page load with `active_run`: re-subscribe.
7. `e2e/s8-solve.spec.ts`: Optimize 5 s → ≥ 1 preview frame observed, `completed`, Breaches = 0, cost below baseline; tick two tours → Optimize selected → the other four tours' rows unchanged; Re-sequence; Undo restores. Screenshot `artifacts/s8-optimized.png`.

**Exit check:** spec passes against a server with the baked graph.
**Fallback:** none.

### S9 — `vrp-core` engine

Read first (R5): `.cache/ref/vrp/vrp-core/examples/{cvrp,pdptw,custom_constraint,custom_objective}.rs`, and how `vrp-pragmatic` uses skills and multi-dimensional loads.

Facts checked against docs.rs for 1.25.0:
- `vrp_core::prelude::*` exports `ProblemBuilder`, `SingleBuilder`, `VehicleBuilder`, `VehicleDetailBuilder`, `GoalContextBuilder`, `CapacityFeatureBuilder`, `TransportFeatureBuilder`, `MinimizeUnassignedBuilder`, `Demand`, `SingleDimLoad`, `TransportCost`, `ActivityCost`, `Solver`, `VrpConfigBuilder`, `Environment`.
- `vrp_core::construction::features` has `create_skills_feature` (built in — no custom constraint needed).
- `VrpConfigBuilder::new(problem).prebuild()?` yields a builder with `with_max_time(Option<usize>)` — **whole seconds** — `with_max_generations`, `with_termination(Box<dyn Termination<…>>)`, `with_init_solutions`. Then `Solver::new(problem, config).solve()?`.

Design: vrp-core solves a single-trip problem without breaks. Breaks and second trips come from the finisher (§5.4). Capabilities: `global`, `regional`, `simultaneous_pickup_delivery`, `multi_dimensional_capacity`, `skills`, `pins`, `incumbents` = true; `resequence`, `multi_trip`, `eu_breaks` = false; `mid_shift` = false until S14.

**Do**
1. Sub-problem from the task's scope (§5.4): free vehicles and free jobs only.
2. Mapping:
   - Transport: implement `TransportCost` over our `Matrix`, selected by profile index (truck 0, van 1); `f64` seconds and metres.
   - Vehicle: start and end at the depot; earliest departure `shift.start`, latest return `shift.end`, latest departure open; `fixed = fixed_cost`, `per_distance = cost_per_km / 1000`, per driving/waiting/service time = `cost_per_hour / 3600`.
   - Capacity: three dimensions (locate the multi-dimensional load type in the source). Demand: static delivery = `delivery`, static pickup = `pickup_empties`, on the same single job.
   - Time window on service start; service duration; skills via the built-in feature.
   - Pins: a job pinned to `v` additionally requires the skill `__pin:<v>`, which only vehicle `v` has. A pinned job whose vehicle is outside the scope is not part of the sub-problem.
   - Goal: minimise unassigned, then cost.
3. One custom termination object provides the millisecond deadline, cancel (observer answered `Break`), progress ticks (≤ every 150 ms: generation, best cost) and incumbents (≤ every 400 ms: best solution → `Plan`, see step 4 → `on_incumbent`). Backstop `with_max_time(Some(ceil(limit_s) + 1))`. Silent logger. Limit worker threads to `SOLVER_THREADS` *(verify)*.
4. Result mapping: per tour the job ids in order → `Stop` items; vehicles without a tour → empty; jobs the engine left out → `unassigned`. Merge with the untouched routes outside the scope into a full plan.
5. Tests (need the baked graph; otherwise `SKIPPED`), each through the full server pipeline (engine + finisher + checks): 5 runs × 5 s global → valid, 0 violations, 0 unassigned, meets Appendix D target 2; print evaluator cost next to the engine's own cost (informational); regional leaves other routes identical; a pinned job stays; cancel after 1 s returns within 1.5 s; a 2 s limit is respected within +500 ms; ≥ 1 incumbent delivered in a 5 s run.
6. Register the engine; default for `Global` and `Regional`. `local-search` stays selectable and remains the engine for `Resequence`.

**Exit check:** tests green; `scripts/smoke.mjs` and `e2e/s8-solve.spec.ts` pass with `vrp-core` as default.
**Fallbacks:** (a) no usable hook for generation/best solution → ticks carry elapsed time only, `incumbents = false` (the UI then shows the sparkline only for this engine); log it. (b) Adapter unusable after R4 → do not register it; `local-search` is the default; log prominently — M1 is then *degraded* on the engine.

### S10 — M1 package, verify, report, stop

**Do**
1. `scripts/run.sh` (idempotent): start `db` through compose if Docker is present (else leave `DATABASE_URL` unset) → `cargo xtask bake all` if `baked/manifest.json` is missing → `npm ci && npm run build` in `frontend/` → `cargo build --release -p vienna-server` → run `target/release/vienna-vrp`.
2. Single-binary proof: copy the binary to an empty temp directory, start it there with only `DATABASE_URL`, run `scripts/smoke.mjs` and all Playwright specs against it.
3. `README.md` (first version): prerequisites, `scripts/run.sh`, dev mode, re-baking, troubleshooting. `NOTICE.md`: OpenStreetMap (ODbL), Protomaps, Stadt Wien (CC BY 4.0), fonts and sprites.
4. Screenshots to `artifacts/m1/`: `01-baseline.png`, `02-violation.png`, `03-live-optimize.png`, `04-optimized.png`.
5. `docs/M1-REPORT.md`: gate table (§7), measured numbers (binary size, startup, bake time, graph and tile sizes, edit latency p50/p95 over 50 calls, 5 solve results per engine), all `DECISIONS.md` and `BLOCKERS.md` entries, known defects, questions (≤ 5).
6. Final message: run command, URL, screenshot paths, degraded items. Stop (R1).

**Exit check:** §7, gate M1.

### S11 — Playback

Frontend only. Playback never changes the plan (C6).

**Do**
1. Store: `clock` (seconds, float), `playing`, `speed ∈ {1, 5, 20, 60, 300}`. Initial `clock = session.initial_clock`. A `requestAnimationFrame` loop advances `clock += dt × speed` and pauses at the end of the Gantt domain. The clock is **not** React state: playhead and trucks subscribe to the store directly and write to the DOM/map.
2. Scrubber strip (28 px) at the top of the Gantt pane: play/pause, speed select, `HH:MM:SS` readout, draggable handle on the Gantt's x-scale; clicking the time axis sets the clock. Space toggles play.
3. Playhead: vertical line across all lanes. Blocks ending before the clock are dimmed (visual only); stops already served get a check mark in the tree and 50 % opacity on the map.
4. `positionAt(route, clock)` → `{ lon, lat, bearing, status }`: before `depart` and after `back` at the depot; during a leg, linear interpolation along the leg's cached geometry by cumulative length (straight line while the geometry is missing); during an activity at its location with status `waiting | service | break | reload`; a disabled vehicle stays at its position at `disabled_at`. Memoise cumulative lengths per geometry.
5. Map source `trucks` (one point per used vehicle), updated every frame with `setData`; symbol = SDF truck icon rotated by `bearing`, vehicle colour, warning glyph when disabled. Hover tooltip: `T1 · en route to Naschmarkt Feinkost · 142 cr on board` (load from the last finished activity).
6. Unit tests for `positionAt` (pure function): before departure, mid-leg (point lies on the polyline, fraction correct), during service, during break, during reload, after return, disabled.
7. `e2e/s11-playback.spec.ts`: set the clock through `window.__vienna.store` to a mid-leg time → the truck feature lies within 30 m of that leg's geometry; play at 300× for one second → clock advanced by 300 s ± 25 %; playhead x matches the scale.

**Exit check:** tests and spec pass; no React re-render per frame (assert with a render counter in e2e mode).
**Fallback:** none.

### S12 — Freeze and breakdown

**Do — backend**
1. `POST …/freeze` using §5.3; history entry label `freeze` (args `at`, optional `vehicle`).
2. Every edit and every engine result already passes `check_constraints`; add API tests on a frozen session: moving a locked stop → 422 K1; moving an onboard delivery to another vehicle → 422 K3; inserting a fresh delivery into an on-road vehicle's current trip → 422 K4, but accepted with `to_new_trip`; a pure pickup into the current trip → accepted and capacity-checked; breakdown → the vehicle's remaining stops are in `unassigned`, its route equals the prefix; freezing earlier than `frozen_at` → 422; Undo restores the unfrozen entry.

**Do — frontend**
3. Scrubber strip: button *Freeze here* with a menu *…with breakdown of* listing vehicles that are on the road at the clock time; disabled when `clock < frozen_at`.
4. Frozen state: locked rows show a lock icon and cannot be dragged; drop positions inside the prefix are disabled; onboard rows carry an *on board* tag; the Gantt region left of `frozen_at` gets the frozen overlay and a solid line labelled `FROZEN 09:15`; locked stops on the map are dimmed with a lock ring.
5. Disabled vehicle: card badge *Out of service since 09:15*, lane striped after that time, truck marker with a warning glyph.
6. Constraint errors (422) are shown as sentences per rule (Appendix F). The client pre-checks K1 and K5 to avoid obviously illegal drops.
7. `e2e/s12-freeze.spec.ts`: clock to 09:15 → freeze with breakdown of an on-road truck → lock icons present, *Unassigned* grew, illegal drag rejected with a toast, Undo removes the freeze.

**Exit check:** tests and spec pass.
**Fallback:** none.

### S13 — Rush orders

**Do — backend**
1. `POST …/inject` as in §5.5 with the presets of Appendix A.4; matrix extension = one `Router::route` per new pair and profile; problem revision + 1; history entry label `inject`.
2. Tests: job appears in `unassigned` with `origin: Rush`; matrix is `(n+1)²`, all entries finite; Undo → previous revision, job gone; Redo; 13th order → 422 `inject_limit`; a point outside the bbox → 422 `not_routable`; the district is set from the polygons.

**Do — frontend**
3. Ribbon toggle *Rush order*: crosshair cursor on the map; a click opens `RushPopover` at that coordinate with the three presets (icon, title, quantities, required skill) and Cancel. Choosing one calls `inject` with `at = max(clock, frozen_at ?? clock)`.
4. The new pin pulses once in the rush accent colour and keeps a distinct ring; its row in *Unassigned* carries a `RUSH` tag. 422 → toast.
5. `e2e/s13-rush.spec.ts`: enable the toggle, click the map at a known street point, pick *Café empties pickup* → *Unassigned* shows `R01`; drag it onto an on-road van → accepted.

**Exit check:** tests and spec pass.
**Fallback:** none.

### S14 — Mid-shift optimisation

`local-search` already honours §5.3. This stage proves it on frozen plans and teaches `vrp-core` the residual problem.

**Do**
1. Test fixture `frozen_fixture()`: scenario 1 → deterministic global solve → freeze at 09:15 with breakdown of the used truck that has the most unlocked stops → inject the three rush orders of Appendix A.3.
2. `local-search` on the fixture, 5 runs × 5 s: K1–K5 hold, scope holds, 0 violations; report the unassigned count.
3. `vrp-core` residual problem. With `e = evaluate(current)`, for every free vehicle `v`, prefix `P`:
   - **A — not started** (`P` empty): normal vehicle; earliest departure `max(shift.start, T)`; extra skill `__fresh`.
   - **B — on a trip** (`P` non-empty, not ending with `Reload`): start location = location of the last locked stop; earliest departure `t0 = max(T, end of the last locked activity)`; end at the depot by `shift.end`; capacity reduced by `occupied = load_after(last locked activity) − Σ delivery(onboard jobs of v)`, floored at zero; fixed cost 0; no `__fresh`.
   - **C — back at the depot** (`P` ends with `Reload`): start at the depot at `max(T, end of that reload)`; full capacity; fixed cost 0; extra skill `__fresh`.
   - Every vehicle has `__pin:<own id>`.
   - Jobs: onboard `j → v` requires `__pin:<v>`; a fresh delivery requires `__fresh`; pure pickups need nothing extra; user pins as in S9.
   - Map back: `route = P + solved stops`. Then the normal pipeline: finisher (its step 4 puts leftover fresh deliveries on new trips), checks.
4. Set `mid_shift = true` for `vrp-core`. Tests on the fixture, 5 runs × 5 s through the server pipeline: K1–K5 and scope hold, 0 violations; unassigned = 0 in ≥ 4 of 5 runs; print costs of both engines.

**Exit check:** tests green; on a frozen session the UI's Optimize uses `vrp-core` without substitution.
**Fallback:** residual mapping not reliable after R4 → leave `mid_shift = false`; frozen tasks are substituted to `local-search` automatically (S5.5), which the UI reports. Log it.

### S15 — Scenarios 2 and 3, M2 report

**Do**
1. Build `innere-stadt-crunch` (Appendix A.2) and `mid-shift-disruption` (Appendix A.3). Calibrate to Appendix D targets 7–10.
2. Scenario select in the ribbon: choosing a scenario opens the session stored under `localStorage["vienna.session.<scenario>"]` or creates one. `initial_clock` positions the playhead.
3. Tests: all three scenarios build; scenario 3's initial state satisfies K1–K5 and target 9; `scenario-report` covers all three.
4. `e2e/m2.spec.ts`: scenario 1: Optimize → clock 09:15 → freeze with breakdown → inject by map click → Optimize → `Unassigned 0`, Breaches 0. Scenario 3: opens frozen with unassigned orders → Optimize → `Unassigned 0`. Scenario 2: Optimize → at least one vehicle with two trips.
5. Screenshots to `artifacts/m2/`; `docs/M2-REPORT.md` (gate M2, numbers, decisions, blockers, ≤ 5 questions). Stop (R1).

**Exit check:** §7, gate M2.
**Fallback:** a scenario that cannot reach its targets after R4 ships with the weaker result; the report states the measured values.

### S16 — Gantt: drag-and-drop, zoom and pan

**Do**
1. Zoom and pan on the shared x-scale: wheel zooms around the cursor (span between 30 min and the full domain); dragging the time axis pans; double-click on the axis or key `0` resets; `+`/`−` zoom. Scrubber, playhead and frozen overlay follow the scale.
2. Dragging blocks (pointer events on the SVG, not `@dnd-kit`): a movement of more than 4 px on an unlocked service block starts a drag with a ghost block. Target lane = lane under the pointer (red if the vehicle is disabled). Insertion index = number of the target route's items whose activity starts before the pointer time, never below the prefix length; a thin marker shows the gap. Drop → `MoveItem`. Break and reload blocks move within their own lane only. `Esc` cancels. Disabled during a run.
3. An *Unassigned* strip (24 px) below the lanes shows unassigned jobs as chips at their window start; chips can be dragged into lanes and blocks onto the strip.
4. `e2e/s16-gantt.spec.ts`: drag a block from lane `T1` into lane `T2` near 10:00 → the tree shows the stop under `T2`; zoom in → a 30-minute grid cell is wider; pan; reset.

**Exit check:** spec passes; edits from tree and Gantt produce identical requests for the same move (unit test of the index computation).
**Fallback:** block dragging unreliable after R4 → ship zoom/pan only; log it.

### S17 — Map extras

**Do**
1. Layer control (top right of the map; toggles persisted): *Districts*, *3D*, *Names*.
2. *Districts*: source `/tiles/districts.geojson`; dashed 1 px lines and the district number at each polygon's centroid (baked fontstack). On by default.
3. Buildings: keep the basemap's building layer visible from zoom 14 in the tokens of Appendix C.
4. *3D*: enables pitch (50°) and drag-rotate and adds a `fill-extrusion` layer on the building source layer (inspect the tiles for the height attribute; 10 m when absent; opacity 0.6). Switching it off resets pitch and bearing to 0.
5. Fit to route: selecting a vehicle card fits the map to that vehicle's legs (padding 60 px, 400 ms).
6. Solo: a *Solo* toggle on the card (key `S` for the selected vehicle) draws all other routes at 12 % opacity, hides their stops and dims their Gantt lanes.
7. *Names*: customer names right of the pins from zoom 14, with halo; collisions may hide names.
8. `e2e/s17-map.spec.ts`: each toggle changes the expected layer visibility; 3D → `map.getPitch() > 0`; selecting a vehicle changes the map centre; solo reduces rendered route features. Screenshot.

**Exit check:** spec passes.
**Fallbacks:** (a) no district file → S3 district fallback (b). (b) extrusions too slow under software GL → keep the feature, skip its assertion in e2e; log it.

### S18 — Pins and edit polish

**Do**
1. Pin toggle on stop rows (icon on hover, solid when pinned) → `Pin` / `Unpin`. Pinned stops show a pin glyph in the Gantt block and a small dot on the map pin.
2. Dragging a pinned stop to another vehicle or to *Unassigned* is refused before the request ("pinned to T2 — unpin first"); the server refuses as well (K5).
3. Inspector shows pin and on-board state. `Delete` removes a selected break or reload row.
4. `e2e/s18-pins.spec.ts`: pin a stop on `V2` → Optimize → still on `V2`; Optimize selected on two other tours → unchanged; unpin.

**Exit check:** spec passes.
**Fallback:** none.

### S19 — German and English

**Do**
1. `src/i18n/` as in Appendix F: typed keys, `t(key, args)`, dictionaries `en.ts` and `de.ts` with identical key sets (enforced by the type), `Intl` formatting with `en-GB` / `de-AT`.
2. Every UI string, violation pill, constraint message, toast and `EntryLabel` goes through `t`. Scenario titles come from `LocalizedText`. Basemap labels stay German in both languages.
3. Toggle `DE | EN` in the ribbon; initial value from `navigator.language`; persisted; `<html lang>` updated.
4. A script fails the build if a string literal with letters appears in JSX text outside `t(...)` (simple lint over `src/components`).
5. `e2e/s19-i18n.spec.ts`: toggle → ribbon button reads `Optimieren`, KPI label `Kosten`, numbers use a decimal comma; back to English. Screenshots in both languages.

**Exit check:** spec passes; no layout overflow in German at 1440×900 (assert no element in the ribbon overflows its box).
**Fallback:** none.

### S20 — Public hosting

**Do — server**
1. Complete §5.8: session rate limit, `MAX_SESSIONS`, TTL sweeper, body limit, headers and CSP, `robots.txt`, `TRUST_PROXY`, `SOLVER_THREADS`. SSE sends a comment line every 15 s as keep-alive.
2. Tests: 11th session within a minute from one IP → 429; body over 64 KB → 413; headers present; sweeper deletes with TTL 0; with one solve slot, three sessions' runs complete in order with `queued` events.
3. Load sanity (script, not CI): 20 sessions, each one 2 s solve, two slots → all complete; record peak memory and total time in `docs/PROGRESS.md`.

**Do — frontend**
4. `AboutDialog` (button `?` in the ribbon): what this is (three sentences), how to use it (the storyline in five lines), what is simplified (break model, no turn restrictions or traffic, rush orders are pickups, cargo of a broken truck is ignored), technology (single Rust binary, vrp-core, contraction hierarchies, MapLibre + PMTiles), attributions, and author / imprint links when configured.
5. All specs run with the CSP enabled; no CSP violation in the console.

**Do — deployment files (written, not executed — answer to G3)**
6. `deploy/Caddyfile` and `deploy/nginx.conf`: TLS reverse proxy to `127.0.0.1:8080`, response buffering off for the events path, read timeout ≥ 120 s, forwarded-for header.
7. `deploy/vienna-vrp.service`: systemd unit with an environment file, `Restart=on-failure`, `DynamicUser=yes`, memory limit.
8. `Dockerfile` (multi-stage: Node build → Rust build with `baked/` from the build context → slim runtime) and a compose profile `app`.
9. `deploy/README.md`: build on the build machine, copy the binary, PostgreSQL, service, proxy, DNS; how to size `MAX_CONCURRENT_SOLVES`; a reminder that a public site in Germany/Austria usually needs an imprint link (`IMPRINT_URL`).

**Exit check:** server tests green; all Playwright specs pass with CSP on. Deployment files are reviewed for syntax only.
**Fallback:** CSP breaks the map and cannot be fixed after R4 → relax the offending directive, document which one; log it.

### S21 — OpenAPI and documents

**Do**
1. `utoipa` annotations on API types and handlers; `GET /api/v1/openapi.json`. Test: the document parses and its path set equals the router's API path set.
2. `docs/ARCHITECTURE.md` (2–3 pages): component diagram; crates and responsibilities; the plan-versus-evaluation principle; the flow of an edit and of a solve (engine → finisher → checks → apply rule); baked-asset pipeline; mid-shift model (K1–K5 in plain words); hosting guards; simplifications.
3. `docs/SOLVER-INTERFACE.md`: the trait, the capability manifest (hard vs. soft), scope, the finisher; a capability table for both engines; "adding an engine" step by step with VROOM as a separate process as the worked example; and **Extension: multi-compartment vehicles** (answer B7) — the types that would be added (`Compartment { id, capacity, allowed_commodities, single_product_only }`, a commodity per job), per-compartment state and violations in the evaluator, a hard capability `multi_compartment`, what a custom vrp-core feature would have to track, and how the tour tree would show compartments. Described only; not implemented.
4. `README.md` final: screenshots, feature list, quick start, links to both documents, limitations.

**Exit check:** test green; documents exist and match the code (names of types and endpoints are checked by `grep` against the sources).
**Fallback:** `utoipa` integration fails after R4 → a hand-written `openapi.json`, kept honest by the same path-set test.

### S22 — Final gate

**Do**
1. `e2e/storyline.spec.ts`: §1.1 steps 1–10 in one run at 1920×1080, and steps 1–3 again at 1440×900. Screenshots `artifacts/m3/01-…10-….png`.
2. `scripts/check.sh`; single-binary proof (S10.2) with the final binary; `scripts/smoke.mjs`.
3. `docs/M3-REPORT.md`: gate M3; final numbers (binary size, startup, memory idle and under the load sanity run, edit latency, solve results of all three scenarios and both engines); every decision and blocker; every degraded item with its cause; known defects.
4. Final message: run command, URL, document and screenshot paths, degraded items. Stop.

**Exit check:** §7, gate M3.

---

## 7. Gates

**M1**

| # | Check | How |
|---|---|---|
| G1 | `scripts/check.sh` passes | command |
| G2 | Release binary runs from an empty directory with only PostgreSQL (or nothing, in memory mode) | S10.2 |
| G3 | No request leaves `127.0.0.1` in any spec | Playwright |
| G4 | Scenario 1 baseline: 6 vehicles, 2–3 breaches, 0 unassigned | API |
| G5 | Drag-and-drop creates and removes a visible violation in tree, Gantt and map; *New trip* creates a reload | `s7-edit` |
| G6 | Optimize with `vrp-core` + finisher meets Appendix D target 2; live preview frames are shown | S9 tests, `s8-solve` |
| G7 | Regional leaves unticked tours untouched; Re-sequence keeps vehicle and trip | tests |
| G8 | Undo / Redo / Reset; session survives a server restart (Postgres mode) | tests |
| G9 | Screenshots in `artifacts/m1/` show a dark, dense, non-overlapping UI | files |

**M2**

| # | Check | How |
|---|---|---|
| G10 | Trucks follow the street geometry; playback does not re-render React per frame | `s11-playback` |
| G11 | Freeze locks per C1; illegal edits are refused with a reason; Undo unfreezes | `s12-freeze` |
| G12 | Breakdown moves remaining stops to *Unassigned*; fresh deliveries only on trips that start at a depot | tests |
| G13 | Rush order by map click lands in *Unassigned*; injection is undoable | `s13-rush` |
| G14 | Mid-shift Optimize: constraints hold, Appendix D targets 9–10 | S14 tests, `m2` |
| G15 | Three scenarios selectable; scenario 3 opens frozen | `m2` |

**M3**

| # | Check | How |
|---|---|---|
| G16 | Gantt drag, zoom, pan | `s16-gantt` |
| G17 | Districts, 3D, names, fit, solo | `s17-map` |
| G18 | Pins survive Optimize | `s18-pins` |
| G19 | German and English complete; no overflow at 1440×900 | `s19-i18n` |
| G20 | Guards of §5.8 active; CSP on; About dialog | S20 tests |
| G21 | `openapi.json` matches the router; both documents exist | S21 |
| G22 | The whole storyline passes in one run | `storyline` |

A milestone is **passed** when its gates pass, **passed (degraded)** when a logged fallback replaced one of: road routing (S2c), basemap (S3b), districts (S3), Postgres (S5), `vrp-core` (S9b), vrp-core mid-shift (S14), Gantt dragging (S16), `utoipa` (S21). It is **failed** only if nothing can be opened in a browser.

---

## 8. Not in scope

Do not build: a multi-compartment scenario (documented only, S21) · solver explanations · presentation mode · login or accounts · traffic delays, cancellations, road closures · several or soft time windows, drop penalties, driving-time caps beyond the break rule · turn restrictions, time-dependent speeds · warm start from the current plan · a third engine · light theme · version list or branching history · resizable panes · CI pipelines · arm64 builds · `git push` · building or testing the Docker image.

---

## Appendix A — Scenarios

Coordinates are approximate anchors; they are snapped at startup (S4.1). Values marked ◇ may be tuned during calibration. All scenarios: shift 05:30–15:30 for every vehicle; `rules = { max_continuous_driving: 16200, break_duration: 2700 }`; `max_trips = 3`.

### A.1 `vienna-morning-wave` — "Morning wave" / „Morgenwelle"

Description EN: *Gastronomy, hotels and retail across all districts; a manual plan with room for improvement.* DE: *Gastronomie, Hotels und Handel in allen Bezirken; ein manueller Plan mit Luft nach oben.*

**Depots**

| id | name | lat | lon |
|---|---|---|---|
| `D-OTK` | Ottakring Getränke-Hub | 48.2124 | 16.3236 |
| `D-INZ` | Inzersdorf Frische-Hub | 48.1448 | 16.3482 |

**Fleet**

| id | label | profile | depot | capacity kg / crates / pallets | skills | fixed € ◇ | €/km ◇ | €/h ◇ | CO₂ g/km ◇ | reload | colour |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `T1` | Truck 1 | truck | `D-OTK` | 9000 / 450 / 18 | `tail_lift` | 180 | 1.10 | 38 | 700 | 20 min | 0 |
| `T2` | Truck 2 | truck | `D-OTK` | 9000 / 450 / 18 | `tail_lift` | 180 | 1.10 | 38 | 700 | 20 min | 1 |
| `T3` | Truck 3 | truck | `D-INZ` | 9000 / 450 / 18 | `tail_lift` | 180 | 1.10 | 38 | 700 | 20 min | 2 |
| `V1` | Van 1 | van | `D-OTK` | 1400 / 55 / 4 | `inner_city_permit`, `chilled_2_6c` | 95 | 0.55 | 32 | 280 | 15 min | 3 |
| `V2` | Van 2 | van | `D-INZ` | 1400 / 55 / 4 | `inner_city_permit`, `chilled_2_6c` | 95 | 0.55 | 32 | 280 | 15 min | 4 |
| `V3` | Van 3 | van | `D-INZ` | 1400 / 55 / 4 | `inner_city_permit`, `chilled_2_6c` | 95 | 0.55 | 32 | 280 | 15 min | 5 |

CO₂ factors are round assumptions for diesel vehicles in city traffic; the About dialog says so.

**Kind templates** ◇ — ranges are inclusive and drawn uniformly (SplitMix64, seed `20261128`, job-id order: crates, then pallets).

| kind | window | service | crates | pallets | empties (share of delivered crates / pallets) | required skills |
|---|---|---|---|---|---|---|
| `inner_gastro` | 06:00–09:30 | 10 min | 6–10 | 0 | 0.8 / – | `inner_city_permit` |
| `gastro` | 07:00–11:00 | 12 min | 12–28 (chilled: 10–14) | 0 | 0.8 / – | chilled ones: `chilled_2_6c` |
| `hotel` | 06:00–09:00 | 15 min | 20–36 | 0–1 | 0.7 / 1.0 | – |
| `supermarket` | 06:00–12:00 | 25 min | 40–80 | 3–5 | 0.5 / 0.5 | `tail_lift` |
| `market` | 08:00–13:00 | 20 min | 60–100 | 2–4 | 0.6 / 0.5 | `tail_lift` |
| `heuriger` | 10:00–14:00 | 15 min | 20–40 | 0 | 0.9 / – | – |

Delivery weight = crates × 14 kg + pallets × 350 kg. Empties weight = crates × 3 kg + pallets × 25 kg. Empties counts are rounded down.

**Customers**

| id | name | kind | district | lat | lon |
|---|---|---|---|---|---|
| C01 | Stephansplatz Café | inner_gastro | 1 | 48.2085 | 16.3731 |
| C02 | Kärntner Straße Bar | inner_gastro | 1 | 48.2040 | 16.3704 |
| C03 | Graben Bar | inner_gastro | 1 | 48.2090 | 16.3695 |
| C04 | Schwedenplatz Imbiss | inner_gastro | 1 | 48.2118 | 16.3776 |
| C05 | Freyung Restaurant | inner_gastro | 1 | 48.2118 | 16.3655 |
| C06 | Albertinaplatz Café | inner_gastro | 1 | 48.2045 | 16.3690 |
| C07 | Naschmarkt Feinkost | gastro (chilled) | 6 | 48.1986 | 16.3634 |
| C08 | Karmelitermarkt Bistro | gastro (chilled) | 2 | 48.2170 | 16.3790 |
| C09 | Praterstern Lokal | gastro | 2 | 48.2186 | 16.3920 |
| C10 | Rochusmarkt Gasthaus | gastro | 3 | 48.2030 | 16.3920 |
| C11 | Wiedner Hauptstraße Beisl | gastro | 4 | 48.1930 | 16.3670 |
| C12 | Margaretenplatz Café | gastro | 5 | 48.1915 | 16.3590 |
| C13 | Mariahilfer Straße Gastro | gastro | 6 | 48.1975 | 16.3480 |
| C14 | Spittelberg Wirtshaus | gastro (chilled) | 7 | 48.2035 | 16.3550 |
| C15 | Josefstädter Straße Café | gastro | 8 | 48.2105 | 16.3480 |
| C16 | Alser Straße Campus-Lokal | gastro | 9 | 48.2150 | 16.3520 |
| C17 | Brunnenmarkt Lokal | gastro (chilled) | 16 | 48.2130 | 16.3370 |
| C18 | Donaukanal Strandbar | gastro | 2 | 48.2115 | 16.3840 |
| C19 | Hauptbahnhof Hotel | hotel | 10 | 48.1852 | 16.3761 |
| C20 | Westbahnhof Hotel | hotel | 15 | 48.1968 | 16.3380 |
| C21 | Schönbrunn Hotel | hotel | 13 | 48.1870 | 16.3040 |
| C22 | Handelskai Hotel | hotel | 20 | 48.2410 | 16.3860 |
| C23 | Favoriten Supermarkt | supermarket | 10 | 48.1745 | 16.3780 |
| C24 | Simmering Supermarkt | supermarket | 11 | 48.1700 | 16.4200 |
| C25 | Meidling Supermarkt | supermarket | 12 | 48.1780 | 16.3300 |
| C26 | Floridsdorf Supermarkt | supermarket | 21 | 48.2570 | 16.3990 |
| C27 | Seestadt Aspern Markt | supermarket | 22 | 48.2250 | 16.5080 |
| C28 | Kagran Getränkemarkt | market | 22 | 48.2430 | 16.4340 |
| C29 | Hütteldorf Getränkemarkt | market | 14 | 48.1970 | 16.2610 |
| C30 | Liesing Getränkemarkt | market | 23 | 48.1350 | 16.2840 |
| C31 | Grinzing Heuriger | heuriger | 19 | 48.2560 | 16.3410 |
| C32 | Nussdorf Heuriger | heuriger | 19 | 48.2600 | 16.3640 |
| C33 | Stammersdorf Heuriger | heuriger | 21 | 48.3020 | 16.4120 |
| C34 | Neustift Heuriger | heuriger | 19 | 48.2480 | 16.3020 |
| C35 | Mauer Heuriger | heuriger | 23 | 48.1500 | 16.2680 |
| C36 | Oberlaa Heuriger | heuriger | 10 | 48.1420 | 16.4000 |

### A.2 `innere-stadt-crunch` — "Innere Stadt" / „Innere Stadt"

Description EN: *District 1: deliveries must start by 09:30, and every stop returns more empties than it receives.* DE: *1. Bezirk: Zustellung bis 09:30, und jeder Stopp gibt mehr Leergut zurück, als er erhält.*

Depots as A.1. Fleet: `V1`, `V2`, `V3`, `T1` with the values of A.1.

Stops: the eight ring customers `C07, C08, C10, C11, C13, C14, C15, C16` of A.1 (same templates), plus twenty `inner_gastro` customers in district 1. Template override for these twenty: crates 6–10, **empties share 1.4** (the vehicle fills up along the trip, so trip length and stop order matter), window 06:00–09:30, service 10 min, skill `inner_city_permit`.

| id | name | lat | lon |
|---|---|---|---|
| I01 | Stephansplatz Café | 48.2085 | 16.3731 |
| I02 | Graben Bar | 48.2090 | 16.3695 |
| I03 | Kohlmarkt Konditorei | 48.2093 | 16.3672 |
| I04 | Michaelerplatz Café | 48.2081 | 16.3667 |
| I05 | Kärntner Straße Bar | 48.2040 | 16.3704 |
| I06 | Neuer Markt Restaurant | 48.2058 | 16.3703 |
| I07 | Albertinaplatz Café | 48.2045 | 16.3690 |
| I08 | Schwedenplatz Imbiss | 48.2118 | 16.3776 |
| I09 | Hoher Markt Beisl | 48.2107 | 16.3729 |
| I10 | Judenplatz Lokal | 48.2116 | 16.3694 |
| I11 | Am Hof Restaurant | 48.2108 | 16.3677 |
| I12 | Freyung Restaurant | 48.2118 | 16.3655 |
| I13 | Schottentor Café | 48.2146 | 16.3625 |
| I14 | Rudolfsplatz Bistro | 48.2138 | 16.3722 |
| I15 | Fleischmarkt Gasthaus | 48.2105 | 16.3760 |
| I16 | Wollzeile Weinbar | 48.2085 | 16.3765 |
| I17 | Stubentor Lokal | 48.2072 | 16.3795 |
| I18 | Schwarzenbergplatz Café | 48.2010 | 16.3740 |
| I19 | Opernring Bar | 48.2025 | 16.3690 |
| I20 | Burgring Café | 48.2045 | 16.3655 |

Baseline: the generator of S4.4.

### A.3 `mid-shift-disruption` — "Mid-shift disruption" / „Störung im laufenden Betrieb"

Description EN: *09:15 — a truck has broken down and three pickup orders have just come in.* DE: *09:15 – ein Lkw ist ausgefallen, drei Abholaufträge sind soeben eingegangen.*

Data = A.1. Built at startup, fully deterministic:
1. Plan = `LocalSearchSolver` in deterministic mode (`Global`, seed 7, 6000 iterations) followed by `finish`.
2. `freeze(at = 33300, breakdown = the used truck with the most unlocked stops at 09:15; ties by id)`.
3. Inject three rush orders at 09:15 (presets of A.4): `R01` `cafe_empties` at 48.2033, 16.3585; `R02` `keg_return` at 48.2290, 16.4120; `R03` `pallet_return` at 48.1920, 16.4150.
4. This state is entry 0 (the baseline for KPI deltas). `initial_clock = 33300`.

### A.4 Rush-order presets

Rush orders are pickups only: `delivery` is zero.

| preset | title EN / DE | pickup kg / crates / pallets | service | skill |
|---|---|---|---|---|
| `cafe_empties` | Café empties pickup / Leergut-Abholung Café | 36 / 12 / 0 | 8 min | – |
| `keg_return` | Event keg return / Fass-Rückholung Event | 300 / 20 / 0 | 12 min | – |
| `pallet_return` | Market pallet return / Paletten-Rückholung Markt | 75 / 0 / 3 | 15 min | `tail_lift` |

`customer_name` = the title in English plus ` #<n>` (the client localises by `preset`); `kind = Rush`; window as in §5.5.

## Appendix B — Routing profiles

Speeds in km/h. `–` = not admissible. `*_link` uses the row of its class unless listed.

| highway | truck | van |
|---|---|---|
| motorway | 70 | 90 |
| trunk | 60 | 70 |
| motorway_link, trunk_link | 40 | 45 |
| primary | 38 | 45 |
| secondary | 32 | 38 |
| tertiary | 28 | 32 |
| unclassified | 25 | 30 |
| residential | 22 | 28 |
| living_street | 8 | 10 |
| pedestrian | – | 6 |

- If `maxspeed` parses as a number and `0.85 × maxspeed` is lower than the table value, use `0.85 × maxspeed`. Non-numeric values are ignored.
- Truck not admissible: `hgv=no`; `maxweight` < 18 (leading number, tonnes); `maxheight` < 3.8 (metres).
- Van not admissible: `maxweight` < 3.5; `maxheight` < 2.8.
- The access drop of S2.2 does not apply to `highway=pedestrian` for the van (it models the inner-city permit).
- Durations in the matrix are the graph weights; there is no separate penalty term.

## Appendix C — UI tokens

| Token | Value |
|---|---|
| App background | `#060911` |
| Panel surface | `#0C121E` |
| Elevated / hover row | `#131C2E` |
| Hairline border | `1px solid #1E293B`; focus `#38BDF8` |
| Text primary / secondary / muted | `#E2E8F0` / `#94A3B8` / `#64748B` |
| UI font | `Inter Variable`, 12–13 px |
| Numeric font | `JetBrains Mono Variable`, `font-variant-numeric: tabular-nums` on every number |
| Vehicle palette (index 0–5) | `#38BDF8`, `#10B981`, `#F59E0B`, `#A78BFA`, `#FB7185`, `#A3E635` |
| OK / on time | `#10B981` |
| Waiting | `#64748B`, hatched |
| Break | `#3B82F6` |
| Warning (window closes within 10 min of service start) | `#F59E0B` |
| Violation | `#EF4444`, 1.5 px outline + pill; pulsing only on the Breaches tile |
| Map: water | `#0A192F` |
| Map: land / background | `#060911` |
| Map: roads | `#162033` (minor) … `#22304A` (major) |
| Map: labels | `#7C8AA5`, halo `#060911` |

Tone: industrial control room — dense, aligned, no decorative gradients, no marketing copy, radius ≤ 6 px, motion ≤ 200 ms.

**Additional tokens (v3)**

| Token | Value |
|---|---|
| Locked row / lock icon | `#475569` |
| Frozen region in the Gantt | overlay `rgba(15, 23, 42, 0.55)`, boundary line `#94A3B8` |
| Reload block / trip divider | `#22D3EE` outline on `#0C121E` |
| Rush order accent | `#FBBF24` |
| Disabled vehicle | stripes `#7F1D1D`, badge `#EF4444` |
| Incumbent preview | tree 70 % opacity; KPI values in `#94A3B8` |
| Pin glyph | `#E2E8F0` |
| District lines / numbers | `#2B3A55` dashed / `#64748B` |
| Buildings / outline | `#0F1726` / `#1B2740` |

## Appendix D — Calibration targets

Tune only ◇ values and, where stated, template parameters. Targets are checked with the baked graph.

**Scenario 1**
1. Baseline: all 6 vehicles used, one trip each, 2–3 violations, 0 unassigned.
2. Global, 10 s, either engine with the finisher, 5 of 5 runs: 0 violations, 0 unassigned, **≤ 4 vehicles**, cost **≤ 0.85 × baseline**; in at least 3 of 5 runs some vehicle drives two trips. Weaker target if unreachable after R4: ≤ 5 vehicles, ≤ 0.92 × baseline.
3. No feasible plan with fewer than 3 vehicles.
4. Baseline idle wait ≥ 30 min.
5. Any `inner_gastro` stop on a truck → `MissingSkill`; `C28` on any van → `CapacityExceeded`.
6. In the baseline at least one tour shows a driving meter ≥ 3 h. Whether an optimised plan needs a break is left open — the rule is proven by unit tests, not by the scenario.

**Scenario 2**
7. Baseline: 4 vehicles, ≤ 3 violations. Global 10 s: 0 violations, 0 unassigned, some van with ≥ 2 trips; ≤ 3 vehicles in at least 3 of 5 runs.
8. A test builds a full van trip and reverses its order → `CapacityExceeded` on crates (empties accumulate).

**Scenario 3**
9. Initial state: frozen at 09:15, exactly one disabled vehicle, ≥ 4 unassigned (3 rush + ≥ 1 from the breakdown), K1–K5 hold.
10. Global 10 s: 0 unassigned and 0 violations in at least 4 of 5 runs.

## Appendix E — Known traps

1. **axum 0.8** — `/{id}` and `/{*rest}`; the old `/:id` panics when the router is built.
2. **`fast_paths`** — call `freeze()` before `prepare`; keep weights ≥ 1; node count is implied by the highest vertex id that has an edge; one path calculator per thread.
3. **`*_link` ways** — without them motorways are disconnected from the city network.
4. **SCC on 10⁵–10⁶ vertices** — iterative, or the stack overflows.
5. **vrp-core time limit** is in whole seconds; millisecond limits need the custom termination. Its own `Profile` type clashes by name with ours — alias on import.
6. **No breaks or reloads inside vrp-core** — the adapter solves single trips without breaks; the finisher adds both. Do not register vrp-core's break or reload features.
7. **`ts-rs`** — 64-bit integers become `bigint`; stay on 32-bit (§2.3).
8. **`sqlx::migrate!`** path is relative to the crate's `Cargo.toml`.
9. **gzip + Range** — compressing a `206` response corrupts PMTiles reads; exclude `/tiles/*`. SSE must not be buffered or compressed.
10. **`rust-embed` in debug builds** reads files from disk on every access; load the large blobs once at startup.
11. **Stale embedded UI** — build the frontend before the release binary; `rerun-if-changed` on `frontend/dist`.
12. **Headless Chromium + MapLibre** — needs software WebGL (e.g. `--use-angle=swiftshader --enable-unsafe-swiftshader --ignore-gpu-blocklist`; check the installed Playwright's docs).
13. **Custom map layers** may only use fontstacks that were baked, or their labels silently vanish.
14. **Attribution** — the OSM/Protomaps attribution control must stay visible.
15. **`to_index`** is counted after removing the dragged item; test same-tour moves in both directions.
16. **Reloads** — a trailing or doubled `Reload` is removed by `normalize` unless locked; never rely on it surviving an edit. A reload does not reset the driving counter.
17. **Incumbents** — SSE carries plans without geometry; never embed polylines in events.
18. **Playback** — the clock must not be React state; 60 updates per second through React will stall the UI.
19. **`map.setStyle`** drops all custom sources and layers; change paint/layout properties instead, or re-add overlays on `style.load`.
20. **CSP** — MapLibre needs `worker-src blob:` and `img-src data: blob:`; test with the CSP on.
21. **SSE behind a proxy** — buffering delays events; send a keep-alive comment every 15 s and set the proxy to unbuffered.
22. **`merge_trips`** — the route that is merged in (`b`) must have an empty prefix; the receiving route (`a`) may be on the road. K4 must hold afterwards.
23. **Thaw rule** — applies once, at the first unlocked item; do not also shift the departure of a vehicle that has a prefix.
24. **Residual vehicles in vrp-core** start at a customer location, not the depot, with fixed cost 0; forgetting either makes mid-shift plans look worse than keeping the old plan.
25. **Undo across an injection** — an entry's plan is only valid with that entry's problem revision.
26. **Regional scope** — the engine sees only the sub-problem; merge its result back into the full plan before the finisher and the checks.

## Appendix F — Languages

`src/i18n/index.ts`: `type Key = keyof typeof en`; `t(key: Key, args?: Record<string, string | number>)` replaces `{name}` placeholders; the active dictionary lives in the store. `de.ts` is typed `Record<Key, string>`, so a missing key is a compile error. Numbers, currency and durations through `Intl.NumberFormat` with `en-GB` / `de-AT`; times always `HH:MM`.

Glossary (binding for labels):

| Key | English | German |
|---|---|---|
| optimize | Optimize | Optimieren |
| optimize_selected | Optimize selected | Auswahl optimieren |
| resequence | Re-sequence | Reihenfolge optimieren |
| undo / redo / reset | Undo / Redo / Reset | Rückgängig / Wiederholen / Zurücksetzen |
| stop_run | Stop | Abbrechen |
| time_limit | Time limit | Zeitlimit |
| engine | Engine | Verfahren |
| scenario | Scenario | Szenario |
| kpi_cost | Cost | Kosten |
| kpi_distance | Distance | Strecke |
| kpi_vehicles | Vehicles | Fahrzeuge |
| kpi_wait | Idle wait | Wartezeit |
| kpi_breaches | Breaches | Verstöße |
| kpi_co2 | CO₂ | CO₂ |
| kpi_cost_per_stop | Cost per stop | Kosten je Stopp |
| unassigned | Unassigned | Unverplant |
| tour / trip / stop | Tour / Trip / Stop | Tour / Fahrt / Stopp |
| new_trip | New trip | Neue Fahrt |
| reload | Reload at depot | Nachladen im Depot |
| break | Break | Fahrtunterbrechung |
| auto_breaks | Add break | Pause einplanen |
| driving_time | Driving time | Lenkzeit |
| empties | Empties | Leergut |
| delivered | delivered | geliefert |
| crates / pallets | crates / pallets | Kisten / Paletten |
| truck / van | 18 t truck / 3.5 t van | Lkw 18 t / Transporter 3,5 t |
| skill_tail_lift | Tail lift | Ladebordwand |
| skill_chilled | Chilled 2–6 °C | Kühlung 2–6 °C |
| skill_inner_city | Inner-city permit | Innenstadt-Berechtigung |
| late | {m} min late | {m} min zu spät |
| over_capacity | {n} {unit} over | {n} {unit} zu viel |
| no_skill | no {skill} | {skill} fehlt |
| shift_overrun | shift +{m} min | Schicht +{m} min |
| drive_over | driving +{m} min | Lenkzeit +{m} min |
| freeze_here | Freeze here | Hier einfrieren |
| with_breakdown | …with breakdown of | … mit Ausfall von |
| frozen | FROZEN {time} | EINGEFROREN {time} |
| out_of_service | Out of service since {time} | Ausgefallen seit {time} |
| on_board | on board | an Bord |
| rush_order | Rush order | Eilauftrag |
| pinned | Pinned | Fixiert |
| districts / view_3d / names / solo | Districts / 3D / Names / Solo | Bezirke / 3D / Namen / Solo |
| queued | Waiting for a free solver slot ({n}) | Warten auf freien Rechenplatz ({n}) |
| applied | Applied | Übernommen |
| kept | Kept current plan — result was not better | Aktueller Plan behalten – Ergebnis war nicht besser |
| substituted | {from} does not support {what}; used {to} | {from} unterstützt {what} nicht; {to} verwendet |
| about | About this demo | Über diese Demo |

`EntryLabel.key` values and their arguments: `baseline`, `move {job, vehicle}`, `unassign {job}`, `new_trip {job, vehicle}`, `break_added {vehicle}`, `item_removed {vehicle}`, `pin {job}`, `unpin {job}`, `optimize {solver, mode, seconds}`, `reset`, `freeze {at, vehicle?}`, `inject {job}`.

Constraint messages by `ConstraintError.rule`:

| Rule | English | German |
|---|---|---|
| K1 | Already driven — locked since {time}. | Bereits gefahren – seit {time} gesperrt. |
| K2 | {vehicle} is out of service. | {vehicle} ist ausgefallen. |
| K3 | The goods for {job} are on {vehicle}; it must stay on that trip. | Die Ware für {job} ist auf {vehicle}; der Stopp muss in dieser Fahrt bleiben. |
| K4 | {vehicle} is on the road without these goods — use a new trip from the depot. | {vehicle} ist ohne diese Ware unterwegs – neue Fahrt ab Depot nötig. |
| K5 | {job} is pinned to {vehicle} — unpin first. | {job} ist auf {vehicle} fixiert – zuerst lösen. |

## Appendix G — Run commands

```bash
scripts/run.sh                                   # everything: db, bake if needed, frontend, release build, run
scripts/dev.sh                                   # db + server on :8080 + Vite on :5173
scripts/check.sh                                 # fmt, clippy, tests, generated types, frontend typecheck + build
cargo xtask bake all                             # routing + tiles + districts (needs network, cached in .cache/)
cargo xtask scenario-report                      # baseline vs. both engines for all scenarios
(cd frontend && npx playwright test)             # e2e against a running server
```
