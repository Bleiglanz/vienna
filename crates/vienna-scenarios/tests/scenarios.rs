#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![allow(clippy::assert_is_empty)] // plain asserts read better in tests
#![allow(clippy::print_stdout)] // reports "not verified" when no baked graph exists

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use vienna_routing::{ChRouter, Districts, HaversineRouter, Router};
use vienna_scenarios::{Scenario, morning_wave};
use vrp_domain::{
    LocalSearchSolver, NullObserver, Plan, Problem, RouteItem, ShiftState, SolveMode, SolveTask, VrpSolver,
    evaluate, pipeline,
};

fn root() -> std::path::PathBuf {
    std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../..")).to_path_buf()
}

fn router() -> &'static dyn Router {
    static R: OnceLock<Box<dyn Router>> = OnceLock::new();
    R.get_or_init(|| {
        if let Ok(b) = std::fs::read(root().join("baked/vienna_routing.bin.zst")) {
            Box::new(ChRouter::from_bytes(&b).unwrap())
        } else {
            println!("calibration targets not verified: no baked graph (HaversineRouter)");
            Box::new(HaversineRouter::new())
        }
    })
    .as_ref()
}

fn districts() -> Districts {
    std::fs::read_to_string(root().join("baked/districts.geojson"))
        .ok()
        .and_then(|t| Districts::from_geojson(&t).ok())
        .unwrap_or_default()
}

fn s1() -> &'static Scenario {
    static S: OnceLock<Scenario> = OnceLock::new();
    S.get_or_init(|| morning_wave(router()).unwrap())
}

fn task(p: &Problem, current: Plan, shift: ShiftState, mode: SolveMode, secs: u64) -> SolveTask {
    SolveTask {
        problem: Arc::new(p.clone()),
        current,
        shift,
        mode,
        time_limit: Duration::from_secs(secs),
        seed: None,
        max_iterations: None,
    }
}

#[test]
fn baseline_targets() {
    let s = s1();
    s.baseline.validate(&s.problem).unwrap();
    let e = evaluate(&s.problem, &s.baseline, &s.shift);
    assert_eq!(e.kpis.vehicles_used, 6, "all six vehicles used");
    assert_eq!(e.kpis.trip_count, 6, "one trip each");
    assert!(
        (2..=3).contains(&e.kpis.violation_count),
        "violations {}",
        e.kpis.violation_count
    );
    assert_eq!(e.kpis.unassigned_count, 0);
    assert!(
        e.kpis.total_wait_s >= 30 * 60,
        "idle wait {}",
        e.kpis.total_wait_s
    );
}

#[test]
fn skill_and_capacity_rules_d5() {
    let s = s1();
    let p = &s.problem;
    let inner = p.jobs.iter().find(|j| j.id == "C01").unwrap();
    let r = vrp_domain::evaluate_route(p, "T1", &[RouteItem::stop(&inner.id)], &ShiftState::default());
    assert!(
        r.activities[0]
            .violations
            .iter()
            .any(|v| matches!(v, vrp_domain::Violation::MissingSkill { .. }))
    );
    for van in ["V1", "V2", "V3"] {
        let r = vrp_domain::evaluate_route(p, van, &[RouteItem::stop("C28")], &ShiftState::default());
        assert!(
            r.violations
                .iter()
                .any(|v| matches!(v, vrp_domain::Violation::CapacityExceeded { .. })),
            "C28 on {van}"
        );
    }
}

#[test]
fn local_search_global_beats_baseline() {
    let s = s1();
    let t = task(
        &s.problem,
        s.baseline.clone(),
        s.shift.clone(),
        SolveMode::Global,
        5,
    );
    let out = pipeline::run(&LocalSearchSolver, &t, &NullObserver).unwrap();
    let base = evaluate(&s.problem, &s.baseline, &s.shift).kpis;
    assert_eq!(out.kpis.violation_count, 0);
    assert_eq!(out.kpis.unassigned_count, 0);
    assert!(
        out.kpis.total_cost <= 0.90 * base.total_cost,
        "{} vs {}",
        out.kpis.total_cost,
        base.total_cost
    );
}

#[test]
fn regional_leaves_other_tours_identical() {
    let s = s1();
    let mode = SolveMode::Regional {
        vehicle_ids: vec!["T1".into(), "V1".into()],
    };
    let t = task(&s.problem, s.baseline.clone(), s.shift.clone(), mode, 2);
    let out = pipeline::run(&LocalSearchSolver, &t, &NullObserver).unwrap();
    for (a, b) in out.plan.routes.iter().zip(&s.baseline.routes) {
        if a.vehicle_id != "T1" && a.vehicle_id != "V1" {
            assert_eq!(a, b, "{} changed", a.vehicle_id);
        }
    }
}

#[test]
fn resequence_keeps_vehicle_and_trip() {
    let s = s1();
    let t = task(
        &s.problem,
        s.baseline.clone(),
        s.shift.clone(),
        SolveMode::Resequence { vehicle_ids: None },
        2,
    );
    let out = pipeline::run(&LocalSearchSolver, &t, &NullObserver).unwrap();
    for (a, b) in out.plan.routes.iter().zip(&s.baseline.routes) {
        let mut ja: Vec<_> = a.items.iter().filter_map(RouteItem::job_id).collect();
        let mut jb: Vec<_> = b.items.iter().filter_map(RouteItem::job_id).collect();
        ja.sort_unstable();
        jb.sort_unstable();
        assert_eq!(ja, jb);
    }
}

#[test]
fn pinned_job_stays_on_its_vehicle() {
    let s = s1();
    let v2 = s.baseline.route("V2").unwrap();
    let job = v2.items.iter().find_map(RouteItem::job_id).unwrap().to_owned();
    let mut shift = ShiftState::default();
    shift.pinned.insert(job.clone(), "V2".into());
    let t = task(&s.problem, s.baseline.clone(), shift, SolveMode::Global, 2);
    let out = pipeline::run(&LocalSearchSolver, &t, &NullObserver).unwrap();
    assert_eq!(out.plan.vehicle_of(&job), Some("V2"));
}

#[test]
fn deterministic_mode_identical_plans() {
    let s = s1();
    let mk = || SolveTask {
        seed: Some(99),
        max_iterations: Some(4000),
        ..task(
            &s.problem,
            s.baseline.clone(),
            s.shift.clone(),
            SolveMode::Global,
            1,
        )
    };
    let a = pipeline::run(&LocalSearchSolver, &mk(), &NullObserver)
        .unwrap()
        .plan;
    let b = pipeline::run(&LocalSearchSolver, &mk(), &NullObserver)
        .unwrap()
        .plan;
    assert_eq!(a, b);
}

#[test]
fn no_feasible_plan_with_two_vehicles_d3() {
    let s = s1();
    let ids: Vec<String> = s.problem.vehicles.iter().map(|v| v.id.clone()).collect();
    for (i, a) in ids.iter().enumerate() {
        for b in &ids[i + 1..] {
            let mut p = s.problem.clone();
            p.vehicles.retain(|v| v.id == *a || v.id == *b);
            let plan = Plan::empty(&p);
            let t = SolveTask {
                seed: Some(1),
                max_iterations: Some(6000),
                ..task(&p, plan, ShiftState::default(), SolveMode::Global, 1)
            };
            let out = LocalSearchSolver.solve(&t, &NullObserver).unwrap();
            let k = evaluate(&p, &out.plan, &ShiftState::default()).kpis;
            assert!(
                k.violation_count + k.unassigned_count > 0,
                "{a}+{b} found a feasible plan"
            );
        }
    }
}

#[test]
fn all_three_scenarios_build() {
    let all = vienna_scenarios::build_all(router(), &districts()).unwrap();
    assert_eq!(all.len(), 3);
    for s in &all {
        s.baseline.validate(&s.problem).unwrap();
        vrp_domain::check_constraints(&s.problem, &s.baseline, &s.shift).unwrap();
    }
}

fn s2() -> &'static Scenario {
    static S: OnceLock<Scenario> = OnceLock::new();
    S.get_or_init(|| vienna_scenarios::innere_stadt(router()).unwrap())
}

#[test]
fn innere_stadt_baseline_target_7() {
    let s = s2();
    s.baseline.validate(&s.problem).unwrap();
    let k = evaluate(&s.problem, &s.baseline, &s.shift).kpis;
    assert_eq!(k.vehicles_used, 4);
    assert!(k.violation_count <= 3, "violations {}", k.violation_count);
    assert_eq!(k.unassigned_count, 0);
}

/// Target 8: a van trip that fits in one order overflows on crates when reversed (empties accumulate).
#[test]
fn reversed_van_trip_overflows_on_crates_target_8() {
    let s = s2();
    let p = &s.problem;
    let crates_violation = |items: &[RouteItem]| {
        let r = vrp_domain::evaluate_route(p, "V1", items, &ShiftState::default());
        r.violations
            .iter()
            .chain(r.activities.iter().flat_map(|a| a.violations.iter()))
            .any(|v| matches!(v, vrp_domain::Violation::CapacityExceeded { dimension, .. } if dimension == "crates"))
    };
    // ring gastro first (large deliveries, fewer empties), then inner-city stops (more empties than deliveries)
    let ring = ["C07", "C08", "C14", "C10", "C11", "C13", "C15", "C16"];
    let inner: Vec<String> = (1..=20).map(|i| format!("I{i:02}")).collect();
    let mut found = false;
    'outer: for r in 1..=ring.len() {
        for k in 1..=inner.len() {
            let mut fwd: Vec<RouteItem> = ring[..r].iter().map(|id| RouteItem::stop(*id)).collect();
            fwd.extend(inner[..k].iter().map(RouteItem::stop));
            if crates_violation(&fwd) {
                break;
            }
            let rev: Vec<RouteItem> = fwd.iter().rev().cloned().collect();
            if crates_violation(&rev) {
                println!("forward fits, reversed overflows: {r} ring + {k} inner stops");
                found = true;
                break 'outer;
            }
        }
    }
    assert!(found);
}
