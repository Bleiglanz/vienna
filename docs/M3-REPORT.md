# M3 report — Polish and public (S16–S22)

Status: **passed**. All three milestones passed; nothing ran degraded (real road routing, offline basemap, district polygons, PostgreSQL, vrp-core incl. mid-shift, Gantt dragging and utoipa are all in place).

## Gate M3

| # | Check | Result | Evidence |
|---|---|---|---|
| G16 | Gantt drag, zoom, pan | ✓ | `s16-gantt`; `moves.test.ts` (tree and Gantt build identical requests) |
| G17 | Districts, 3D, names, fit, solo | ✓ | `s17-map` |
| G18 | Pins survive Optimize | ✓ | `s18-pins` (+ K5 API test, vrp-core pin test) |
| G19 | German and English complete; no overflow at 1440×900 | ✓ | `s19-i18n` (2 tests), typed dictionaries, `lint:strings` in `check.sh` |
| G20 | Guards of §5.8 active; CSP on; About dialog | ✓ | `tests/guards.rs` (6), `s20-about` (no CSP violation), whole suite runs with the CSP |
| G21 | `openapi.json` matches the router; both documents exist | ✓ | `tests/openapi.rs`; `docs/ARCHITECTURE.md`, `docs/SOLVER-INTERFACE.md`; `scripts/doc-check.sh` |
| G22 | The whole storyline passes in one run | ✓ | `e2e/storyline.spec.ts` steps 1–10 at 1920×1080 and steps 1–3 at 1440×900; screenshots `artifacts/m3/01…11` |

Final verification (S22.2): `scripts/check.sh` OK; final binary copied to an empty directory and started with only `DATABASE_URL` (+ a raised session rate limit for the test client): `scripts/smoke.mjs` OK, **all 15 Playwright specs pass** (3.5 min).

## Final numbers

| Item | Value |
|---|---|
| Release binary | 76.9 MB (UI, basemap, glyphs, sprites, districts, routing graph embedded) |
| Startup | 0.28 s to "ready", 0.31 s until `/health` answers |
| Memory | idle RSS 344 MB; 372 MB after the full e2e suite; peak 367 MB in the load run (20 sessions × 2 s solves, 2 slots, 20.1 s) |
| Edit latency (50 moves, PostgreSQL) | p50 10.1 ms, p95 11.0 ms (memory store: p50 1.4 ms, p95 2.2 ms) |
| Routing graph | 156 915 vertices, 8.4 MB, load 0.13 s, query ≈ 0.05 ms |
| Basemap | 39.2 MB PMTiles (z ≤ 15), glyphs 11.1 MB, districts 71 kB |
| Tests | Rust: domain 61 + routing 7 + scenarios 11 + vrp-core 9 + server 31 (+ 60 type-export tests); frontend unit 13; Playwright 15 specs |

Solve results — global, 10 s, 5 runs per engine (engine + finisher), baseline in brackets:

| Scenario | local-search | vrp-core |
|---|---|---|
| 1 Morning wave (1953.72 €, 6 veh, 2 breaches) | 1190–1225 € (61–63 %), 3 veh, 0 breaches, 0 open | 1210–1399 € (62–72 %), 3–4 veh, 0 breaches, 0 open |
| 2 Innere Stadt (900.01 €, 4 veh, 3 breaches) | 637.4–637.5 € (71 %), 3 veh, 7 trips, 0 breaches | 637.4–639.3 € (71 %), 3 veh, 7 trips, 0 breaches |
| 3 Mid-shift disruption (1092.52 €, 11 open orders) | 1731.13 €, 0 open, 0 breaches | 1731.13 €, 0 open, 0 breaches |

Scenario 3 lists 6 used vehicles out of 5 available: the broken-down truck's driven prefix still counts as a used route.

## Decisions

Every entry in `docs/DECISIONS.md` applies (S0–S22). The most consequential:
- Milestone stops skipped by the user's instruction; all reports were still written.
- Baseline generator: capacity-aware dealing; scenario 2 reloads when full.
- vrp-core: termination via the public `termination` field (builder bug in 1.25.0), `Quota` for the millisecond deadline, scoped relay thread, residual mid-shift mapping with `__pin`/`__fresh` skills.
- UI: `@dnd-kit/core` insert-before targets shared with the Gantt through one `moveOp`; playback clock outside React; KPI units in the labels so German fits at 1440 px.
- Additive contract changes: `Health.about`, `StartedEvent.missing`, `SolveObserver::cancelled()`, label keys `reload_added` / `item_moved`.

## Blockers

- Docker not installed (no sudo): compose file, `Dockerfile` and proxy configs are provided but not built or run; PostgreSQL was verified with a user-level cluster (`scripts/pg.sh`).

## Known defects and limitations

- Appendix D target 6 (baseline tour with ≥ 3 h continuous driving): 2.5 h measured.
- vrp-core results vary with machine load (3–4 vehicles in scenario 1); local search is steadier on these instances.
- vrp-core's thread limit uses `Parallelism::new_with_cpus`; rayon's global pool is not resized.
- Toasts from a previous scenario can remain visible for a few seconds after switching.
- Simplifications as stated in the About dialog (single 45-minute break block at stops, no traffic/turn restrictions, rush orders are pickups, broken truck's cargo ignored); multi-compartment vehicles are documented only.

## How to run

```bash
cd ~/src/vienna-vrp
scripts/run.sh                 # → http://127.0.0.1:8080
```
