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
