# Solver interface

Engines are interchangeable behind one synchronous trait in `vrp-domain`. The server never trusts an engine: every result goes through the same finisher and checks, and every number shown comes from `evaluate()`.

## 1. The trait

```rust
pub trait VrpSolver: Send + Sync + std::fmt::Debug {
    fn name(&self) -> &'static str;                 // "local-search" | "vrp-core"
    fn capabilities(&self) -> SolverCapabilities;
    /// Blocking. Returns within `time_limit + 500 ms`. The returned plan covers all vehicles and jobs.
    fn solve(&self, task: &SolveTask, observer: &dyn SolveObserver) -> Result<SolveOutcome, SolveError>;
}

pub struct SolveTask {
    pub problem: Arc<Problem>, pub current: Plan, pub shift: ShiftState,
    pub mode: SolveMode,                            // Global | Regional { vehicle_ids } | Resequence { vehicle_ids? }
    pub time_limit: Duration,
    pub seed: Option<u64>, pub max_iterations: Option<u64>,   // both set → deterministic
}

pub trait SolveObserver: Send + Sync {
    fn on_progress(&self, tick: ProgressTick) -> ControlFlow<()>;   // Break = cancel
    fn on_incumbent(&self, plan: &Plan);                            // a new best complete plan
    fn cancelled(&self) -> bool { false }
}
```

The server runs `solve` inside `tokio::task::spawn_blocking`, so engines may block and use their own threads.

## 2. Capability manifest

```rust
pub struct SolverCapabilities {
    pub global: bool, pub regional: bool, pub resequence: bool,
    pub simultaneous_pickup_delivery: bool, pub multi_dimensional_capacity: bool, pub skills: bool,
    pub pins: bool, pub mid_shift: bool, pub multi_trip: bool, pub eu_breaks: bool, pub incumbents: bool,
}
```

| Kind | Capabilities | What happens if missing |
|---|---|---|
| **Hard** (task cannot run) | the task's mode (`global` / `regional` / `resequence`); `mid_shift` when `shift.frozen_at` is set; `pins` when any job is pinned | the server runs `local-search` instead and reports `substituted_from` plus the missing capabilities; the UI says "vrp-core does not support re-sequencing; used local-search" |
| **Soft** (compensated) | `multi_trip`, `eu_breaks` | the finisher adds reloads (`merge_trips`, "new trip" insertions) and breaks (`place_breaks`) |
| **Soft** (cosmetic) | `incumbents` | the UI shows the progress sparkline without live route previews |

`SolverCapabilities::missing_for(mode, shift)` computes the hard requirements; the selection logic lives in the solve handler.

| Capability | `local-search` | `vrp-core` |
|---|---|---|
| global / regional | ✓ / ✓ | ✓ / ✓ |
| resequence | ✓ | — (substituted) |
| simultaneous pickup & delivery | ✓ | ✓ (static pickup + static delivery on one job) |
| multi-dimensional capacity | ✓ (kg, crates, pallets) | ✓ (`MultiDimLoad`) |
| skills | ✓ | ✓ (built-in skills feature) |
| pins | ✓ | ✓ (`__pin:<vehicle>` skill) |
| mid_shift | ✓ | ✓ (residual problem, cases A/B/C) |
| multi_trip | ✓ (creates reloads) | — (finisher) |
| eu_breaks | ✓ (`place_breaks` per move) | — (finisher) |
| incumbents | ✓ | ✓ (custom `Termination` reads the best individual) |

## 3. Scope

Free vehicles `F` = the mode's vehicles minus disabled ones. Free items = unlocked items on `F`'s routes; for `Global` and `Regional` also every unassigned job. `check_scope(before, after, task)` verifies that everything outside the scope — other vehicles' routes, locked prefixes — is identical, and for `Resequence` that each job stays in its vehicle and trip and the pool is unchanged. An engine may therefore solve a *sub-problem* (vrp-core sees only `F` and the free jobs) as long as it merges its answer back into a full plan.

## 4. The finisher

`finish(task, plan, caps, deadline)` runs after every engine, engine-independent:

1. `normalize` (drop trailing and empty-trip reloads outside the locked prefix);
2. if `!eu_breaks`: `place_breaks` on every free route;
3. if `!multi_trip` and not re-sequencing: `merge_trips` — repeatedly append a whole free route `b` (empty prefix, no pins, skills covered) to another free route `a` after a reload, taking the pair with the largest positive saving and no violations;
4. if not re-sequencing: insert each unassigned job at the cheapest position on a free route that adds no violation and breaks no constraint, including "new trip";
5. if free routes still have violations or ≥ 150 ms remain: local search within the scope until the deadline;
6. `normalize`.

The server gives the engine 80 % of the time limit when steps 2–3 apply, 100 % otherwise. Afterwards `validate`, `check_constraints` and `check_scope` must pass, else the run fails and the plan is unchanged. The apply rule keeps the current plan unless the result is lexicographically no worse in `(violations, unassigned, cost)`.

## 5. Adding an engine — worked example: VROOM as a separate process

1. **Create a crate** `vrp-engine-vroom` depending on `vrp-domain` only.
2. **Declare capabilities honestly.** VROOM handles time windows, multi-dimensional capacity, skills and shipments, but has no notion of our locked prefixes, multi-trip reloads or EU breaks: `global`, `regional`, `skills`, `multi_dimensional_capacity`, `simultaneous_pickup_delivery`, `pins` (via a per-vehicle skill as in the vrp-core adapter) = true; `resequence`, `mid_shift`, `multi_trip`, `eu_breaks`, `incumbents` = false. The server then substitutes frozen and re-sequence tasks automatically, and the finisher adds reloads and breaks.
3. **Build the sub-problem from the scope** (`SolveTask::free_vehicles`, unlocked items, pool). Write VROOM's JSON input: `vehicles` with `start`/`end` = depot location index, `time_window` = shift, `capacity` = `[kg, crates, pallets]`, `skills` (integer-coded), `costs` (`fixed`, `per_hour`, `per_km`); `jobs` with `location_index`, `service`, `delivery`, `pickup`, `time_windows`, `skills`; and a `matrices` object per profile from `Problem.matrix` (durations and distances in our location indices).
4. **Run the process** with `std::process::Command` (`vroom -i input.json -t <threads> -l <seconds>`), with the deadline as a hard kill timer: spawn, wait with timeout, `kill` on deadline or when `observer.cancelled()`; report a few `ProgressTick`s with elapsed time only.
5. **Map the answer back**: for each VROOM route the job ids in order → `RouteItem::Stop`; vehicles without a route → empty; unassigned → pool; merge with the routes outside the scope into a full `Plan`.
6. **Register it** in `vienna_server::engines_with_threads` and in `xtask`'s `extra_engines`. Nothing else changes: the UI lists engines from `SessionView.solvers`, the finisher and checks run as for any engine, and `scenario-report` compares it with the others.
7. **Test** through `pipeline::run` like `crates/vrp-engine-core/tests/vrp_core.rs`: valid plan, 0 violations, scope (regional), pins, time limit + 500 ms, cancel.

## 6. Extension: multi-compartment vehicles (answer B7 — described, not implemented)

Beverage and fresh-goods distribution often uses trucks with separate chambers (ambient / chilled / frozen), each with its own capacity and rules about which products may share it.

**Types that would be added** (`vrp-domain`):

```rust
pub struct Compartment {
    pub id: String,
    pub capacity: LoadVector,
    pub allowed_commodities: Vec<String>,   // e.g. ["ambient"], ["chilled", "dairy"]
    pub single_product_only: bool,          // e.g. a tank chamber
}
// Vehicle gains:  pub compartments: Vec<Compartment>   (empty = today's single body)
// Job gains:      pub commodity: String
```

**Evaluator.** The load state becomes a vector per compartment. At trip start each delivery is assigned to a compartment that allows its commodity (deterministic first-fit by compartment order, or an explicit assignment stored in the plan if the dispatcher may choose); empties go back into the compartment they came from. New violations: `CompartmentOverflow { compartment, dimension, excess }`, `CommodityNotAllowed { compartment, commodity }`, `MixedProducts { compartment }`. The route-level `peak_load` becomes per compartment.

**Capability.** A new hard capability `multi_compartment`; a task whose problem has any vehicle with compartments requires it. Engines without it are substituted by the local search (which only needs the new evaluator).

**vrp-core.** A custom feature with a `FeatureConstraint` checking the per-compartment load on `MoveContext::Activity`, and a `FeatureState` that keeps per-compartment load intervals in the route state (similar to how the built-in capacity feature tracks `MultiDimLoad` intervals), plus a cheap estimate for the insertion heuristic. Commodity–compartment compatibility can be pre-encoded as skills when every commodity has exactly one admissible compartment type.

**UI.** The tour card shows one bar per compartment (label, fill %, commodity chips); stop rows carry a commodity chip; the Gantt block's load tooltip lists compartments; violation pills name the compartment ("chilled +12 cr"). Freezing and on-board goods would remember the compartment the goods were loaded into.
