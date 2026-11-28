# M1 report — Core (S0–S10)

Status: **passed**. No fallback replaced a gate item; the only blocker (no Docker) is covered by a user-level PostgreSQL cluster.

## Gate M1

| # | Check | Result | Evidence |
|---|---|---|---|
| G1 | `scripts/check.sh` passes | ✓ | fmt, clippy (pedantic, `-D warnings`), all Rust tests, generated TS types unchanged, typecheck, 13 vitest tests, string lint, build |
| G2 | Release binary runs from an empty directory with only PostgreSQL | ✓ | binary copied to an empty temp dir, `DATABASE_URL` only: smoke OK, Playwright s6/s7/s8 pass |
| G3 | No request leaves 127.0.0.1 | ✓ | `s6-map` asserts zero foreign requests (tiles, glyphs, sprites, districts all served by the binary) |
| G4 | Scenario 1 baseline: 6 vehicles, 2–3 breaches, 0 unassigned | ✓ | 6 vehicles, 1 trip each, 2 breaches, 0 unassigned (`vienna-scenarios` tests) |
| G5 | Drag-and-drop creates/removes a visible violation in tree, Gantt and map; *New trip* creates a reload | ✓ | `s7-edit` |
| G6 | Optimize with vrp-core + finisher meets Appendix D target 2; live preview frames | ✓ | 5/5 runs: 0/0, ≤ 4 vehicles, ≤ 0.85 × baseline, multi-trip 5/5 (`vrp-engine-core` tests); `s8-solve` observes preview frames |
| G7 | Regional leaves unticked tours untouched; Re-sequence keeps vehicle and trip | ✓ | domain, scenario, server and vrp-core tests; `s8-solve` |
| G8 | Undo / Redo / Reset; session survives a restart (Postgres) | ✓ | server API tests; restart check in S5 |
| G9 | Screenshots show a dark, dense, non-overlapping UI | ✓ | `artifacts/m1/01-baseline.png` … `04-optimized.png` |

## Measured numbers

| Item | Value |
|---|---|
| Release binary (UI + baked assets embedded) | 76.2 MB |
| Startup to listening | 0.30 s (routing graph load 0.13 s, three scenarios 0.15 s) |
| Idle RSS | 344 MB (embedded assets mapped); 361 MB after the e2e specs |
| Routing bake | 13 s, 0.8 GB peak; 156 915 vertices; truck 236 k / van 254 k edges; file 8.4 MB; query 0.04–0.06 ms |
| Tiles bake | 21 s; `vienna.pmtiles` 39.2 MB (z ≤ 15); glyphs 11.1 MB (3 fontstacks); districts 71 kB |
| Edit latency (50 moves) | memory store p50 1.4 ms / p95 2.2 ms; PostgreSQL p50 9.7 ms / p95 10.6 ms |
| Smoke (2 s solve over SSE) | 2.1 s end to end |

Solve results, scenario 1, global 10 s, 5 runs per engine (engine + finisher; machine also running other work):

| Engine | Cost € (run 1–5) | Vehicles | Breaches / unassigned | Share of baseline 1 953.72 € |
|---|---|---|---|---|
| local-search | 1216.18 · 1196.03 · 1192.54 · 1189.95 · 1224.59 | 3 · 3 · 3 · 3 · 3 | 0 / 0 | 61–63 % |
| vrp-core | 1210.43 · 1330.66 · 1399.06 · 1333.69 · 1361.83 | 3 · 4 · 4 · 4 · 4 | 0 / 0 | 62–72 % |

## Deviations and decisions

All entries of `docs/DECISIONS.md` up to S10 apply. The most visible ones:
- The milestone stop of R1 is skipped by instruction ("continue without asking questions, implement all milestones to the end").
- Baseline generator: capacity-aware dealing and a slightly wider repair candidate set (2 violations instead of 24 with the literal rule).
- vrp-core: termination installed by replacing `EvolutionConfig::termination` (the builder ignores `with_termination` in 1.25.0); a `Quota` enforces the millisecond deadline.
- Frontend drag-and-drop: `@dnd-kit/core` insert-before targets shared with the Gantt via one `moveOp` function.

## Blockers

- Docker / `docker compose` not installed (no sudo). `docker-compose.yml` is written but unverified; PostgreSQL verified with `scripts/pg.sh` (user-level cluster from the system binaries, same URL as compose).

## Known defects / open items

- Appendix D target 6 (a baseline tour with ≥ 3 h continuous driving) measures 2.5 h; no ◇ value drives it and no weaker target exists (R6: reported, not forced).
- vrp-core quality varies with machine load (3–4 vehicles); local-search is the more stable engine on this instance.
- Thread limit for vrp-core uses `Parallelism::new_with_cpus`; the global rayon pool is not reconfigured.

## Questions

None blocking. Per instruction, work continues directly with M2.
