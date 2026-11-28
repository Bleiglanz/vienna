# Decisions

`stage | decision | reason`

- S0 | Milestone stops of R1 are skipped; all milestones run back-to-back | The human instructed: "continue without asking questions, implement all milestones to the end". Milestone reports are still written.
- S0 | Stages run sequentially by one agent (no parallel lanes) | §6.0 allows numeric order without parallel agents.
- S0 | Added `vitest` (dev) for pure frontend unit tests (`positionAt`, index computation) | S11.6 and S16 ask for unit tests of pure TS functions; Playwright is not a unit runner.
- S0 | Removed `oxlint` from the Vite template | Not part of §3.2; the string lint of S19.4 is a small script.
- S0 | Docker not installed; Postgres via a user-level cluster (`initdb` from `/usr/lib/postgresql/*/bin`) under `.cache/pg` instead of compose | No sudo needed; compose file is still written.
- S1 | `normalize` also removes a reload that closes a trip without stops (covers leading reloads and reloads separated only by breaks) | Moving the first stop of a trip away would otherwise leave an invalid plan (invariant 3).
- S1 | `place_breaks` skips a drive violation whose insertion position directly follows a `Break`, and never exceeds two breaks including locked ones | Otherwise a violation inside a locked prefix or a single over-long leg yields two adjacent useless breaks; invariant 5.
- S1 | Edit logic (`EditOp`, `apply_edit`, `EntryLabel`) lives in `vrp-domain` | It is pure and needs unit tests; the server only wires it to HTTP.
- S1 | Extra label keys `reload_added` and `item_moved` | `InsertReload` and moving a break/reload within a tour have no key in Appendix F.
- S1 | `merge_trips` appends b's items without breaks but keeps b's own reloads | Collapsing b's trips into one trip would often break capacity; superset of the spec's `b.stops`.
- S1 | Local-search iteration = one candidate evaluation; deterministic finisher uses 3 000 evaluations, no clock | §5.4 leaves "iteration" open; finish() must stay deterministic for scenario 3.
- S1 | `vehicles_available` = vehicles not disabled | §5.1 does not define it; a broken-down truck is not available.
- S2 | Test 'truck ≥ van duration' compares both profiles between the truck-snapped nodes | The van snaps Stephansplatz into the pedestrian zone (6 km/h) while the truck snaps to a road outside it, so their own snaps are not comparable.
- S4 | Baseline dealing skips vehicles whose single-trip start load would exceed capacity (falls back to skill-only when nothing fits) | Pure skill round-robin overloaded every van (24 violations) and the one-stop repair cannot lower a count while a van's start load stays over capacity.
- S4 | Baseline repair considers the first violating stop first, then every other stop of a violating route; the earliest candidate whose best move lowers the count wins | With only the first violating stop the repair stalled at 4 violations.
- S4 | No ◇ value changed: Appendix A defaults kept | Targets 1–5 hold with them; D6 (≥ 3 h continuous driving in the baseline) measures 2.5 h — left as measured per R6 (no weaker target stated, no ◇ value drives continuous driving).
- S4 | Solve pipeline (`vrp_domain::pipeline::run`: engine → finisher → validate → K1–K5 → scope) lives in the domain crate | Server, scenario report and tests must run the same code.
- S4 | All three scenarios are defined now (shared builder); scenario 2/3 calibration follows in S15 | Avoids writing the builder twice.
- S5 | Freeze and inject endpoints implemented now (not 501) | The domain logic exists already; S12/S13 add their tests and UI.
- S5 | `Health` carries an extra `about` object (author/imprint from env) | The About dialog needs it; additive to §5.5.
- S5 | SSE `started` carries `missing: [capability]` | The substitution toast names the missing capability (Appendix F `substituted`); additive.
- S5 | `SolveObserver::cancelled()` default method; `VrpSolver: Debug` | The finisher stops 100 ms after a cancel; the engine registry is part of a Debug state. Both additive.
- S5 | Server keeps a write-through in-memory session cache (loaded from the store on a miss) | Edits stay O(1) in Postgres mode; restarts reload from the database.
- S5 | Leg geometries are prefixed/suffixed with the requested pin positions | Routes visibly reach the pins instead of ending at the snapped node.
- S5 | Docker unavailable: Postgres verification uses `scripts/pg.sh` (user-level cluster on 127.0.0.1:54329, same URL as compose) | §S5 fallback allows memory-only; a real Postgres is better evidence.
- S6 | Stages S6–S8 implemented and committed together; the UI already contains the hooks of S11–S19 (playback clock, freeze menu, rush popover, layer toggles, pins, i18n) | The components are shared; writing them once avoids three rewrites. Each later stage still gets its own spec and commit.
- S6 | MapLibre 6 worker loaded through `maplibre-gl/dist/maplibre-gl-worker.mjs?url` + `setWorkerUrl` | Vite does not emit the separate worker module otherwise ("Worker failed to load").
- S6 | Custom map images prefixed `vd-` | The baked dark sprite already contains an `arrow` image.
- S6 | Map container sized with width/height 100 % | `.maplibregl-map` forces `position: relative`, which collapsed an `absolute inset-0` container to 0 px.
- S6 | Ribbon: undo/redo/reset as icon buttons with tooltips, time limit as a select, rush toggle on the map | Seven KPI tiles plus all controls must fit at 1440 px in German without overflow.
- S7 | Drag-and-drop uses `@dnd-kit/core` draggable/droppable rows (insert-before targets) with pointer collision detection instead of `@dnd-kit/sortable` | Multi-container sorting with live reordering is fragile; insert-before targets map 1:1 onto `MoveItem` and the shared `moveOp` (same code as the Gantt).
- S7 | Violation pills show localized skill names (`no Inner-city permit`) instead of raw ids | Appendix F `no_skill {skill}` with skill glossary labels.
- S8 | `vitest` limited to `src/` | Playwright specs live in `e2e/`.
