#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![allow(clippy::assert_is_empty)] // plain asserts read better in tests
#![allow(clippy::print_stdout)] // prints costs (informational) and SKIPPED
//! vrp-core through the full pipeline (engine + finisher + checks), S9.5.

use std::ops::ControlFlow;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use vienna_routing::{ChRouter, Router};
use vienna_scenarios::{Scenario, morning_wave};
use vrp_domain::{
    NullObserver, Plan, ProgressTick, RouteItem, ShiftState, SolveMode, SolveObserver, SolveTask, VrpSolver,
    evaluate, pipeline,
};
use vrp_engine_core::VrpCoreSolver;

fn scenario() -> Option<&'static Scenario> {
    static S: OnceLock<Option<Scenario>> = OnceLock::new();
    S.get_or_init(|| {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../baked/vienna_routing.bin.zst");
        let bytes = std::fs::read(path).ok()?;
        let router = ChRouter::from_bytes(&bytes).ok()?;
        Some(morning_wave(&router as &dyn Router).unwrap())
    })
    .as_ref()
}

fn task(s: &Scenario, mode: SolveMode, ms: u64, shift: ShiftState) -> SolveTask {
    SolveTask {
        problem: Arc::new(s.problem.clone()),
        current: s.baseline.clone(),
        shift,
        mode,
        time_limit: Duration::from_millis(ms),
        seed: None,
        max_iterations: None,
    }
}

const ENGINE: VrpCoreSolver = VrpCoreSolver {
    threads: 2,
    mid_shift: true,
};

#[derive(Default)]
struct Counting {
    incumbents: AtomicU32,
    progress: AtomicU32,
    cancel_after: Option<Duration>,
    t0: OnceLock<Instant>,
}

impl SolveObserver for Counting {
    fn on_progress(&self, _tick: ProgressTick) -> ControlFlow<()> {
        self.progress.fetch_add(1, Ordering::SeqCst);
        let t0 = *self.t0.get_or_init(Instant::now);
        match self.cancel_after {
            Some(d) if t0.elapsed() >= d => ControlFlow::Break(()),
            _ => ControlFlow::Continue(()),
        }
    }
    fn on_incumbent(&self, _plan: &Plan) {
        self.incumbents.fetch_add(1, Ordering::SeqCst);
    }
}

#[test]
fn global_five_runs_meet_target_2() {
    let Some(s) = scenario() else {
        println!("SKIPPED: no baked graph");
        return;
    };
    let base = evaluate(&s.problem, &s.baseline, &s.shift).kpis;
    let mut multi = 0;
    for run in 0..5 {
        let t = task(s, SolveMode::Global, 5000, ShiftState::default());
        let raw = ENGINE.solve(&t, &NullObserver).unwrap();
        let raw_cost = evaluate(&s.problem, &raw.plan, &s.shift).kpis.total_cost;
        let out = pipeline::run(&ENGINE, &t, &NullObserver).unwrap();
        let e = evaluate(&s.problem, &out.plan, &s.shift);
        println!(
            "run {run}: evaluator {:.2} € ({} vehicles, {} trips) · engine-only plan {:.2} € · baseline {:.2} €",
            out.kpis.total_cost, out.kpis.vehicles_used, out.kpis.trip_count, raw_cost, base.total_cost
        );
        assert_eq!(out.kpis.violation_count, 0);
        assert_eq!(out.kpis.unassigned_count, 0);
        assert!(out.kpis.vehicles_used <= 4, "vehicles {}", out.kpis.vehicles_used);
        assert!(out.kpis.total_cost <= 0.85 * base.total_cost);
        if e.routes.iter().any(|r| r.trips >= 2) {
            multi += 1;
        }
    }
    assert!(multi >= 3, "multi-trip in {multi} of 5 runs");
}

#[test]
fn regional_leaves_other_routes_identical() {
    let Some(s) = scenario() else { return };
    let t = task(
        s,
        SolveMode::Regional {
            vehicle_ids: vec!["T2".into(), "V2".into()],
        },
        2000,
        ShiftState::default(),
    );
    let out = pipeline::run(&ENGINE, &t, &NullObserver).unwrap();
    for (a, b) in out.plan.routes.iter().zip(&s.baseline.routes) {
        if a.vehicle_id != "T2" && a.vehicle_id != "V2" {
            assert_eq!(a, b);
        }
    }
}

#[test]
fn pinned_job_stays() {
    let Some(s) = scenario() else { return };
    let job = s
        .baseline
        .route("V3")
        .unwrap()
        .items
        .iter()
        .find_map(RouteItem::job_id)
        .unwrap()
        .to_owned();
    let mut shift = ShiftState::default();
    shift.pinned.insert(job.clone(), "V3".into());
    let out = pipeline::run(&ENGINE, &task(s, SolveMode::Global, 2000, shift), &NullObserver).unwrap();
    assert_eq!(out.plan.vehicle_of(&job), Some("V3"));
}

#[test]
fn cancel_returns_quickly() {
    let Some(s) = scenario() else { return };
    let obs = Counting {
        cancel_after: Some(Duration::from_secs(1)),
        ..Counting::default()
    };
    let t0 = Instant::now();
    let _ = obs.t0.set(t0);
    let out = ENGINE
        .solve(&task(s, SolveMode::Global, 30_000, ShiftState::default()), &obs)
        .unwrap();
    let took = t0.elapsed();
    println!("cancel after 1 s returned in {took:?}");
    assert!(took < Duration::from_millis(1500), "{took:?}");
    out.plan.validate(&s.problem).unwrap();
}

#[test]
fn time_limit_respected_and_incumbents_delivered() {
    let Some(s) = scenario() else { return };
    let obs = Counting::default();
    let t0 = Instant::now();
    ENGINE
        .solve(&task(s, SolveMode::Global, 2000, ShiftState::default()), &obs)
        .unwrap();
    let took = t0.elapsed();
    println!("2 s limit took {took:?}");
    assert!(took < Duration::from_millis(2500), "{took:?}");
    let obs = Counting::default();
    ENGINE
        .solve(&task(s, SolveMode::Global, 5000, ShiftState::default()), &obs)
        .unwrap();
    let n = obs.incumbents.load(Ordering::SeqCst);
    println!(
        "incumbents in 5 s: {n}, progress ticks: {}",
        obs.progress.load(Ordering::SeqCst)
    );
    assert!(n >= 1);
}

#[test]
fn single_thread_still_finds_a_solution() {
    let Some(s) = scenario() else { return };
    let engine = VrpCoreSolver {
        threads: 1,
        mid_shift: true,
    };
    let out = pipeline::run(
        &engine,
        &task(s, SolveMode::Global, 3000, ShiftState::default()),
        &NullObserver,
    )
    .unwrap();
    assert_eq!(out.kpis.unassigned_count, 0);
}
