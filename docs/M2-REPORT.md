# M2 report — Shift in motion (S11–S15)

Status: **passed**.

## Gate M2

| # | Check | Result | Evidence |
|---|---|---|---|
| G10 | Trucks follow the street geometry; playback does not re-render React per frame | ✓ | `s11-playback` (truck < 30 m from the leg polyline; < 5 renders of App/Gantt during 1 s at 300×) |
| G11 | Freeze locks per C1; illegal edits refused with a reason; Undo unfreezes | ✓ | API tests K1/K3/K4 + `s12-freeze` (Appendix F sentence as toast) |
| G12 | Breakdown moves remaining stops to *Unassigned*; fresh deliveries only on trips that start at a depot | ✓ | `freeze_with_breakdown_locks_and_unassigns`, K4 API test, `breakdown_stops_are_fresh_and_go_out_from_a_depot` |
| G13 | Rush order by map click lands in *Unassigned*; injection is undoable | ✓ | `s13-rush`, `rush_orders` API test (undo → previous revision) |
| G14 | Mid-shift Optimize: constraints hold, Appendix D targets 9–10 | ✓ | both engines 5 × 5 s on the frozen fixture: K1–K5 + scope, 0 violations, 0 unassigned 5/5; `m2` |
| G15 | Three scenarios selectable; scenario 3 opens frozen | ✓ | `m2` |

## Numbers

| Scenario | Baseline | local-search (5 runs, 10 s) | vrp-core (5 runs, 10 s) |
|---|---|---|---|
| 1 Morning wave | 1953.72 €, 6 veh, 2 breaches | 1190–1225 €, 3 veh, 0 breaches | 1210–1399 €, 3–4 veh, 0 breaches |
| 2 Innere Stadt | 900.01 €, 4 veh, 7 trips, 3 breaches | 637.4–637.5 €, 3 veh, 7 trips | 637.4–639.3 €, 3 veh, 7 trips |
| 3 Mid-shift disruption | 1092.52 € with 11 open orders | 1731.13 €, 0 open, 0 breaches | 1731.13 €, 0 open, 0 breaches |

Scenario 3's cost rises because the eleven open orders (eight from the broken truck, three rush pickups) are now served; the breakdown truck's prefix remains in the plan.

## Decisions and blockers

See `docs/DECISIONS.md` (S11–S15): playback clock integrates real time and `pause()` accounts for sparse frames; scenario 2 baseline reloads when full; vrp-core `mid_shift` enabled after the residual tests. No new blockers.

## Known defects

- Scenario 3: both engines converge to the same plan in every run (the residual problem is small); good for demos, not a benchmark.
- Toasts of the previous scenario may still be visible for up to four seconds after switching scenarios.

## Questions

None blocking; continuing with M3 per instruction.
