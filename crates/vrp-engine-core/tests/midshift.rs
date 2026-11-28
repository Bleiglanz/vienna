#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![allow(clippy::assert_is_empty)] // plain asserts read better in tests
#![allow(clippy::print_stdout)] // prints costs of both engines (S14.4) and SKIPPED
//! Mid-shift optimisation on the frozen fixture (S14): both engines through the full pipeline.

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use vienna_routing::{ChRouter, Districts, Router};
use vienna_scenarios::{Scenario, mid_shift};
use vrp_domain::{
    LocalSearchSolver, NullObserver, ShiftState, SolveMode, SolveTask, VrpSolver, check_constraints,
    evaluate, pipeline,
};
use vrp_engine_core::VrpCoreSolver;

/// Scenario 1 → deterministic solve → freeze 09:15 with the busiest truck broken → three rush orders.
fn frozen_fixture() -> Option<&'static Scenario> {
    static S: OnceLock<Option<Scenario>> = OnceLock::new();
    S.get_or_init(|| {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
        let bytes = std::fs::read(format!("{root}/baked/vienna_routing.bin.zst")).ok()?;
        let router = ChRouter::from_bytes(&bytes).ok()?;
        let districts = std::fs::read_to_string(format!("{root}/baked/districts.geojson"))
            .ok()
            .and_then(|t| Districts::from_geojson(&t).ok())
            .unwrap_or_default();
        Some(mid_shift(&router as &dyn Router, &districts).unwrap())
    })
    .as_ref()
}

fn task(s: &Scenario) -> SolveTask {
    SolveTask {
        problem: Arc::new(s.problem.clone()),
        current: s.baseline.clone(),
        shift: s.shift.clone(),
        mode: SolveMode::Global,
        time_limit: Duration::from_secs(5),
        seed: None,
        max_iterations: None,
    }
}

#[test]
fn fixture_is_frozen_with_one_breakdown_and_open_orders() {
    let Some(s) = frozen_fixture() else {
        println!("SKIPPED: no baked graph");
        return;
    };
    assert_eq!(s.shift.frozen_at, Some(33_300));
    assert_eq!(s.shift.disabled.len(), 1);
    assert!(
        s.baseline.unassigned.len() >= 4,
        "unassigned {}",
        s.baseline.unassigned.len()
    );
    check_constraints(&s.problem, &s.baseline, &s.shift).unwrap();
    s.baseline.validate(&s.problem).unwrap();
}

fn five_runs(engine: &dyn VrpSolver) -> (u32, Vec<f64>) {
    let s = frozen_fixture().unwrap();
    let mut zero_unassigned = 0;
    let mut costs = Vec::new();
    for _ in 0..5 {
        let t = task(s);
        // the pipeline checks validate, K1–K5 and the scope
        let out = pipeline::run(engine, &t, &NullObserver).unwrap();
        check_constraints(&s.problem, &out.plan, &s.shift).unwrap();
        assert_eq!(out.kpis.violation_count, 0);
        if out.kpis.unassigned_count == 0 {
            zero_unassigned += 1;
        }
        costs.push(out.kpis.total_cost);
    }
    (zero_unassigned, costs)
}

#[test]
fn local_search_mid_shift() {
    if frozen_fixture().is_none() {
        return;
    }
    let (ok, costs) = five_runs(&LocalSearchSolver);
    println!("local-search mid-shift: unassigned = 0 in {ok}/5 · costs {costs:.2?}");
    assert!(ok >= 4);
}

#[test]
fn vrp_core_residual_mid_shift() {
    let Some(s) = frozen_fixture() else { return };
    let engine = VrpCoreSolver {
        threads: 2,
        mid_shift: true,
    };
    assert!(
        engine
            .capabilities()
            .missing_for(&SolveMode::Global, &s.shift)
            .is_empty()
    );
    let (ok, costs) = five_runs(&engine);
    let base = evaluate(&s.problem, &s.baseline, &s.shift).kpis.total_cost;
    println!("vrp-core mid-shift: unassigned = 0 in {ok}/5 · costs {costs:.2?} · frozen plan {base:.2}");
    assert!(ok >= 4);
}

#[test]
fn breakdown_stops_are_fresh_and_go_out_from_a_depot() {
    let Some(s) = frozen_fixture() else { return };
    let out = pipeline::run(
        &VrpCoreSolver {
            threads: 2,
            mid_shift: true,
        },
        &task(s),
        &NullObserver,
    )
    .unwrap();
    // every fresh delivery that was unassigned is now behind a reload (or on a not-yet-started vehicle)
    let shift: &ShiftState = &s.shift;
    for r in &out.plan.routes {
        let plen = shift.prefix_len(&r.vehicle_id);
        let mid_trip = plen > 0 && r.items[plen - 1] != vrp_domain::RouteItem::Reload;
        if !mid_trip {
            continue;
        }
        let first_reload = r.items[plen..]
            .iter()
            .position(|i| *i == vrp_domain::RouteItem::Reload)
            .map(|p| p + plen);
        for (i, it) in r.items.iter().enumerate().skip(plen) {
            let Some(j) = it.job_id() else { continue };
            let job = s.problem.jobs.iter().find(|x| x.id == j).unwrap();
            let fresh = !job.delivery.is_zero() && !shift.onboard.contains_key(j);
            if fresh {
                assert!(
                    first_reload.is_some_and(|fr| fr < i),
                    "{j} is fresh but on {}'s current trip",
                    r.vehicle_id
                );
            }
        }
    }
}
