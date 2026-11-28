//! The server's solve pipeline (§5.4): engine → finisher → validate → K1–K5 → scope.
//! Engine-independent, so tests, reports and the server run exactly the same code.

use std::time::{Duration, Instant};

use crate::eval::evaluate;
use crate::finisher::finish;
use crate::shift::check_constraints;
use crate::solver::{SolveError, SolveObserver, SolveTask, VrpSolver, check_scope};
use crate::types::{Kpis, Plan};

#[derive(Clone, Debug)]
pub struct PipelineOutcome {
    pub plan: Plan,
    pub kpis: Kpis,
    pub generations: u32,
    pub engine_ms: u32,
    pub total_ms: u32,
}

/// Runs `engine` on `task`, then the finisher and all checks. The engine gets 80 % of the
/// time limit when the finisher has to add breaks or trips, else 100 %.
pub fn run(
    engine: &dyn VrpSolver,
    task: &SolveTask,
    observer: &dyn SolveObserver,
) -> Result<PipelineOutcome, SolveError> {
    let caps = engine.capabilities();
    let t0 = Instant::now();
    let finisher_work = !caps.eu_breaks || (!caps.multi_trip && !task.mode.is_resequence());
    let mut engine_task = task.clone();
    if finisher_work && !task.deterministic() {
        engine_task.time_limit = task.time_limit.mul_f64(0.8);
    }
    let out = engine.solve(&engine_task, observer)?;
    let deadline = (!task.deterministic()).then(|| {
        if observer.cancelled() {
            Instant::now() + Duration::from_millis(100)
        } else {
            t0 + task.time_limit.max(Duration::from_millis(200))
        }
    });
    let plan = finish(task, &out.plan, &caps, deadline);
    plan.validate(&task.problem)
        .map_err(|e| SolveError::Engine(format!("result invalid: {e}")))?;
    check_constraints(&task.problem, &plan, &task.shift)
        .map_err(|e| SolveError::Engine(format!("result breaks {}: {e}", e.rule)))?;
    check_scope(&task.current, &plan, task).map_err(|e| SolveError::Engine(e.to_string()))?;
    let kpis = evaluate(&task.problem, &plan, &task.shift).kpis;
    Ok(PipelineOutcome {
        plan,
        kpis,
        generations: out.generations,
        engine_ms: out.elapsed_ms,
        total_ms: u32::try_from(t0.elapsed().as_millis()).unwrap_or(u32::MAX),
    })
}

/// Apply rule (§5.5): apply iff `(violations, unassigned, cost)` is lexicographically ≤ current.
pub fn better_or_equal(new: &Kpis, current: &Kpis) -> bool {
    (new.violation_count, new.unassigned_count) < (current.violation_count, current.unassigned_count)
        || ((new.violation_count, new.unassigned_count)
            == (current.violation_count, current.unassigned_count)
            && new.total_cost <= current.total_cost + 1e-9)
}
