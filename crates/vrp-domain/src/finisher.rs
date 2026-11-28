//! Engine-independent finisher, `merge_trips` and the built-in `LocalSearchSolver` (§5.4).

use std::time::{Duration, Instant};

use crate::eval::{It, place_breaks_its};
use crate::plan::{normalize_its, trip_count_its};
use crate::rng::SplitMix64;
use crate::search::{Budget, Search, State};
use crate::solver::{
    NullObserver, SolveError, SolveObserver, SolveOutcome, SolveTask, SolverCapabilities, VrpSolver,
};
use crate::types::Plan;

/// Deterministic finisher runs use this many evaluations for its improvement step.
const DETERMINISTIC_FINISH_ITERS: u64 = 3_000;

/// `finish(task, plan, caps, deadline)`. `deadline == None` means deterministic.
pub fn finish(task: &SolveTask, plan: &Plan, caps: &SolverCapabilities, deadline: Option<Instant>) -> Plan {
    let s = Search::new(task);
    // 1. normalize
    let mut plan = plan.clone();
    plan.normalize(&task.shift);
    let mut st = s.state_from(&plan);
    // 2. breaks
    if !caps.eu_breaks {
        for &v in &s.free {
            let its = place_breaks_its(s.p, &s.lk, v, &st.items[v], s.ctx[v]);
            st.sums[v] = s.eval(v, &its);
            st.items[v] = its;
        }
    }
    // 3. merge trips
    if !caps.multi_trip && !task.mode.is_resequence() {
        merge_trips_state(&s, &mut st);
    }
    let obs = NullObserver;
    let mut budget = Budget::new(None, None, &obs);
    // 4. strict insertion of the pool
    if !task.mode.is_resequence() {
        s.insert_pool(&mut st, true, &mut budget);
    }
    // 5. improvement
    let mut rng = SplitMix64::new(task.seed.unwrap_or(0x5EED_F1E1));
    let st = if let Some(d) = deadline {
        {
            let remaining = d.saturating_duration_since(Instant::now());
            if s.free_violations(&st) > 0 || remaining >= Duration::from_millis(150) {
                let mut b = Budget::new(
                    Some(d.max(Instant::now() + Duration::from_millis(50))),
                    None,
                    &obs,
                );
                let mut seed_rng = SplitMix64::new(rng.next_u64() ^ time_seed());
                s.improve(st, &mut seed_rng, &mut b)
            } else {
                st
            }
        }
    } else {
        let mut b = Budget::new(None, Some(DETERMINISTIC_FINISH_ITERS), &obs);
        s.improve(st, &mut rng, &mut b)
    };
    // 6. normalize
    let mut out = s.to_plan(&st);
    out.normalize(&task.shift);
    out
}

fn time_seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| {
            u64::try_from(d.as_nanos() & u128::from(u64::MAX)).unwrap_or(0)
        })
}

/// `merge_trips` on a plan (§5.4).
pub fn merge_trips(task: &SolveTask, plan: &Plan) -> Plan {
    let s = Search::new(task);
    let mut st = s.state_from(plan);
    merge_trips_state(&s, &mut st);
    s.to_plan(&st)
}

fn merge_trips_state(s: &Search<'_>, st: &mut State) {
    loop {
        let mut best: Option<(f64, usize, usize, Vec<It>)> = None;
        for &a in &s.free {
            for &b in &s.free {
                if a == b || !st.sums[b].used || !s.prefix[b].is_empty() {
                    continue;
                }
                let b_jobs: Vec<usize> = st.items[b]
                    .iter()
                    .filter_map(|i| if let It::Stop(j) = i { Some(*j) } else { None })
                    .collect();
                if b_jobs.iter().any(|&j| s.pinned[j].is_some()) {
                    continue;
                }
                let va = &s.p.vehicles[a];
                if b_jobs
                    .iter()
                    .flat_map(|&j| &s.p.jobs[j].required_skills)
                    .any(|sk| !va.skills.iter().any(|h| h == sk))
                {
                    continue;
                }
                let mut cand = st.items[a].clone();
                cand.push(It::Reload);
                // b's trip structure is kept: its own reloads stay.
                cand.extend(st.items[b].iter().copied().filter(|i| *i != It::Break));
                let cand = normalize_its(&cand, s.ctx[a].plen);
                let cand = place_breaks_its(s.p, &s.lk, a, &cand, s.ctx[a]);
                if trip_count_its(&cand) > usize::from(va.max_trips) {
                    continue;
                }
                let sa = s.eval(a, &cand);
                if sa.violations > 0 {
                    continue;
                }
                let saving = st.sums[a].cost + st.sums[b].cost - sa.cost;
                if saving > 1e-6 && best.as_ref().is_none_or(|x| saving > x.0) {
                    best = Some((saving, a, b, cand));
                }
            }
        }
        let Some((_, a, b, cand)) = best else { return };
        st.sums[a] = s.eval(a, &cand);
        st.items[a] = cand;
        st.trips[a] = trips_of(&st.items[a], s.ctx[a].plen);
        let empty: Vec<It> = Vec::new();
        st.sums[b] = s.eval(b, &empty);
        st.items[b] = empty;
        st.trips[b] = vec![Vec::new()];
    }
}

fn trips_of(items: &[It], plen: usize) -> Vec<Vec<usize>> {
    let mut t = vec![Vec::new()];
    for it in &items[plen.min(items.len())..] {
        match it {
            It::Stop(j) => {
                if let Some(l) = t.last_mut() {
                    l.push(*j);
                }
            }
            It::Reload => t.push(Vec::new()),
            It::Break => {}
        }
    }
    t
}

/// The built-in engine: cheapest insertion + iterated local search. All capabilities.
#[derive(Debug, Default, Clone, Copy)]
pub struct LocalSearchSolver;

impl VrpSolver for LocalSearchSolver {
    fn name(&self) -> &'static str {
        "local-search"
    }

    fn capabilities(&self) -> SolverCapabilities {
        SolverCapabilities::ALL
    }

    fn solve(&self, task: &SolveTask, observer: &dyn SolveObserver) -> Result<SolveOutcome, SolveError> {
        task.current
            .validate(&task.problem)
            .map_err(|e| SolveError::InvalidInput(e.to_string()))?;
        let s = Search::new(task);
        let det = task.deterministic();
        let deadline = (!det).then(|| Instant::now() + task.time_limit);
        let mut budget = Budget::new(deadline, if det { task.max_iterations } else { None }, observer);
        let mut rng = SplitMix64::new(task.seed.unwrap_or_else(time_seed));
        let mut st = s.state_from(&task.current);
        if !task.mode.is_resequence() {
            s.clear_free(&mut st);
            s.insert_pool(&mut st, false, &mut budget);
        }
        let best = s.improve(st, &mut rng, &mut budget);
        let mut plan = s.to_plan(&best);
        plan.normalize(&task.shift);
        Ok(SolveOutcome {
            plan,
            generations: budget.generation,
            elapsed_ms: budget.elapsed_ms(),
        })
    }
}
