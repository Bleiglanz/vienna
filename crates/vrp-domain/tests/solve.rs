#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![allow(clippy::many_single_char_names, clippy::assert_is_empty)] // short names and plain asserts keep hand-computed tests readable
//! Local search, finisher and scope on synthetic problems.

use std::sync::Arc;
use std::time::{Duration, Instant};

use vrp_domain::rng::SplitMix64;
use vrp_domain::testkit::{five, random_plan, random_problem, route, stops, vehicle};
use vrp_domain::{
    LocalSearchSolver, NullObserver, Plan, Problem, Profile, RouteItem, ShiftState, SolveMode, SolveTask,
    SolverCapabilities, VrpSolver, check_constraints, check_scope, evaluate, finish, freeze, merge_trips,
};

fn task(p: &Problem, plan: Plan, shift: ShiftState, mode: SolveMode, ms: u64) -> SolveTask {
    SolveTask {
        problem: Arc::new(p.clone()),
        current: plan,
        shift,
        mode,
        time_limit: Duration::from_millis(ms),
        seed: None,
        max_iterations: None,
    }
}

fn run(t: &SolveTask) -> Plan {
    let out = LocalSearchSolver.solve(t, &NullObserver).unwrap();
    let plan = finish(
        t,
        &out.plan,
        &SolverCapabilities::ALL,
        Some(Instant::now() + Duration::from_millis(100)),
    );
    plan.validate(&t.problem).unwrap();
    check_constraints(&t.problem, &plan, &t.shift).unwrap();
    check_scope(&t.current, &plan, t).unwrap();
    plan
}

#[test]
fn global_solve_assigns_everything_on_random_problem() {
    let mut rng = SplitMix64::new(3);
    let mut p = random_problem(&mut rng, 12, 4);
    for v in &mut p.vehicles {
        v.skills.push("chilled_2_6c".into());
        v.capacity = vrp_domain::LoadVector::new(5000, 400, 10);
    }
    let start = random_plan(&mut rng, &p);
    let t = task(&p, start.clone(), ShiftState::default(), SolveMode::Global, 400);
    let plan = run(&t);
    let before = evaluate(&p, &start, &ShiftState::default()).kpis;
    let after = evaluate(&p, &plan, &ShiftState::default()).kpis;
    assert_eq!(after.unassigned_count, 0);
    assert!(after.violation_count <= before.violation_count);
}

#[test]
fn deterministic_mode_is_reproducible() {
    let mut rng = SplitMix64::new(9);
    let p = random_problem(&mut rng, 12, 3);
    let start = random_plan(&mut rng, &p);
    let mk = || SolveTask {
        seed: Some(7),
        max_iterations: Some(3000),
        ..task(&p, start.clone(), ShiftState::default(), SolveMode::Global, 0)
    };
    let a = LocalSearchSolver.solve(&mk(), &NullObserver).unwrap().plan;
    let b = LocalSearchSolver.solve(&mk(), &NullObserver).unwrap().plan;
    assert_eq!(a, b);
    let fa = finish(&mk(), &a, &SolverCapabilities::ALL, None);
    let fb = finish(&mk(), &b, &SolverCapabilities::ALL, None);
    assert_eq!(fa, fb);
}

#[test]
fn regional_leaves_other_routes_identical() {
    let mut rng = SplitMix64::new(5);
    let p = random_problem(&mut rng, 12, 4);
    let start = random_plan(&mut rng, &p);
    let mode = SolveMode::Regional {
        vehicle_ids: vec!["V0".into(), "V1".into()],
    };
    let plan = run(&task(&p, start.clone(), ShiftState::default(), mode, 300));
    assert_eq!(plan.routes[2], start.routes[2]);
    assert_eq!(plan.routes[3], start.routes[3]);
}

#[test]
fn resequence_keeps_vehicle_and_trip() {
    let mut rng = SplitMix64::new(11);
    let p = random_problem(&mut rng, 12, 3);
    let start = random_plan(&mut rng, &p);
    let plan = run(&task(
        &p,
        start,
        ShiftState::default(),
        SolveMode::Resequence { vehicle_ids: None },
        300,
    ));
    plan.validate(&p).unwrap();
}

#[test]
fn pinned_job_stays_on_its_vehicle() {
    let mut rng = SplitMix64::new(13);
    let p = random_problem(&mut rng, 12, 3);
    let mut start = random_plan(&mut rng, &p);
    // ensure J01 is on V2 and pinned there
    for r in &mut start.routes {
        r.items.retain(|i| i.job_id() != Some("J01"));
    }
    start.unassigned.retain(|j| j != "J01");
    start.routes[2].items.push(RouteItem::stop("J01"));
    start.normalize(&ShiftState::default());
    let mut shift = ShiftState::default();
    shift.pinned.insert("J01".into(), "V2".into());
    let plan = run(&task(&p, start, shift, SolveMode::Global, 300));
    assert_eq!(plan.vehicle_of("J01"), Some("V2"));
}

#[test]
fn merge_trips_reduces_vehicles_on_two_van_case() {
    let mut p = five();
    p.vehicles[0].profile = Profile::Van;
    p.vehicles.push(vehicle("B", Profile::Van));
    p.vehicles[0].capacity.crates = 20;
    p.vehicles[1].capacity.crates = 20;
    let start = Plan {
        routes: vec![route("A", stops(&["J1", "J2"])), route("B", stops(&["J3", "J4"]))],
        unassigned: vec![],
    };
    let t = task(&p, start.clone(), ShiftState::default(), SolveMode::Global, 100);
    let merged = merge_trips(&t, &start);
    let e = evaluate(&p, &merged, &ShiftState::default());
    assert_eq!(e.kpis.vehicles_used, 1);
    assert_eq!(e.kpis.violation_count, 0);
    assert_eq!(e.kpis.trip_count, 2);
    assert!(e.kpis.total_cost < evaluate(&p, &start, &ShiftState::default()).kpis.total_cost);
}

#[test]
fn frozen_solve_respects_k1_to_k5() {
    let mut rng = SplitMix64::new(21);
    let mut p = random_problem(&mut rng, 12, 4);
    for v in &mut p.vehicles {
        v.skills.push("chilled_2_6c".into());
    }
    let start = random_plan(&mut rng, &p);
    let (frozen, shift) = freeze(&p, &start, &ShiftState::default(), 9 * 3600, Some("V1")).unwrap();
    let plan = run(&task(&p, frozen, shift, SolveMode::Global, 400));
    plan.validate(&p).unwrap();
}
