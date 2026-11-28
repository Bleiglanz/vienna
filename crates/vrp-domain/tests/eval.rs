#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![allow(clippy::many_single_char_names, clippy::assert_is_empty)] // short names and plain asserts keep hand-computed tests readable
//! Hand-computed evaluator tests on `testkit::five()`:
//! durations 600 s × |i − j|, distances 5 km × |i − j|, service 300 s,
//! fixed 100 €, 1 €/km, 36 €/h, reload 900 s, shift 06:00–16:00.

use vrp_domain::testkit::{five, route, stops};
use vrp_domain::{
    ActivityKind, Plan, RouteItem, ShiftState, TimeWindow, Violation, evaluate, evaluate_route, place_breaks,
};

const H6: i32 = 21_600;

fn plan_a(items: Vec<RouteItem>) -> Plan {
    Plan {
        routes: vec![route("A", items)],
        unassigned: vec![],
    }
}

fn with_unassigned(mut plan: Plan, p: &vrp_domain::Problem) -> Plan {
    let on: Vec<String> = plan
        .routes
        .iter()
        .flat_map(|r| r.items.iter().filter_map(|i| i.job_id().map(str::to_owned)))
        .collect();
    plan.unassigned = p
        .jobs
        .iter()
        .map(|j| j.id.clone())
        .filter(|j| !on.contains(j))
        .collect();
    plan
}

#[test]
fn on_time_route() {
    let p = five();
    let r = evaluate_route(&p, "A", &stops(&["J1", "J2"]), &ShiftState::default());
    assert!(r.used);
    assert_eq!(r.depart, H6);
    assert_eq!(r.activities[0].arrival, H6 + 600);
    assert_eq!(r.activities[0].end, H6 + 900);
    assert_eq!(r.activities[1].arrival, H6 + 1500);
    assert_eq!(r.back, H6 + 3000);
    assert_eq!(r.distance_m, 20_000);
    assert_eq!(r.driving_s, 2400);
    assert_eq!(r.service_s, 600);
    assert_eq!(r.legs.len(), 3);
    assert!((r.cost - 150.0).abs() < 1e-9, "cost {}", r.cost);
    assert!((r.co2_kg - 10.0).abs() < 1e-9);
    assert_eq!(r.violation_count(), 0);
    assert_eq!(r.start_load.crates, 20);
    assert_eq!(r.activities[1].load_after.crates, 0);
}

#[test]
fn early_arrival_waits() {
    let mut p = five();
    p.jobs[1].time_window.start = 25_200;
    let r = evaluate_route(&p, "A", &stops(&["J1", "J2"]), &ShiftState::default());
    assert_eq!(r.activities[1].arrival, H6 + 1500);
    assert_eq!(r.activities[1].wait, 25_200 - (H6 + 1500));
    assert_eq!(r.activities[1].start, 25_200);
    assert_eq!(r.waiting_s, 2100);
}

#[test]
fn departure_shifted_to_avoid_waiting_at_first_stop() {
    let mut p = five();
    p.jobs[1].time_window.start = 25_200;
    let r = evaluate_route(&p, "A", &stops(&["J2"]), &ShiftState::default());
    assert_eq!(r.depart, 24_000);
    assert_eq!(r.activities[0].arrival, 25_200);
    assert_eq!(r.activities[0].wait, 0);
}

#[test]
fn late_arrival() {
    let mut p = five();
    p.jobs[1].time_window.end = 22_800;
    let r = evaluate_route(&p, "A", &stops(&["J1", "J2"]), &ShiftState::default());
    assert_eq!(
        r.activities[1].violations,
        vec![Violation::LateArrival { late_by_s: 300 }]
    );
}

#[test]
fn empties_overflow_mid_trip_although_start_load_fits() {
    let mut p = five();
    p.jobs[0].pickup_empties.crates = 95;
    let r = evaluate_route(&p, "A", &stops(&["J1", "J2"]), &ShiftState::default());
    assert!(r.violations.is_empty(), "start load fits");
    assert_eq!(r.activities[0].load_after.crates, 105);
    assert_eq!(
        r.activities[0].violations,
        vec![Violation::CapacityExceeded {
            dimension: "crates".into(),
            excess: 5
        }]
    );
    assert!(r.activities[1].violations.is_empty());
}

#[test]
fn missing_skill() {
    let mut p = five();
    p.jobs[0].required_skills = vec!["chilled_2_6c".into()];
    let r = evaluate_route(&p, "A", &stops(&["J1"]), &ShiftState::default());
    assert_eq!(
        r.activities[0].violations,
        vec![Violation::MissingSkill {
            skill: "chilled_2_6c".into()
        }]
    );
}

#[test]
fn shift_overrun() {
    let mut p = five();
    p.vehicles[0].shift = TimeWindow {
        start: H6,
        end: 24_000,
    };
    let r = evaluate_route(&p, "A", &stops(&["J1", "J2"]), &ShiftState::default());
    assert_eq!(r.violations, vec![Violation::ShiftOverrun { by_s: 600 }]);
}

#[test]
fn unused_vehicle_costs_nothing() {
    let p = five();
    let r = evaluate_route(&p, "A", &[], &ShiftState::default());
    assert!(!r.used);
    assert!(r.cost.abs() < f64::EPSILON);
    assert!(r.legs.is_empty());
    let e = evaluate(&p, &with_unassigned(plan_a(vec![]), &p), &ShiftState::default());
    assert_eq!(e.kpis.vehicles_used, 0);
    assert_eq!(e.kpis.unassigned_count, 4);
    assert!(e.kpis.cost_per_stop.abs() < f64::EPSILON);
}

#[test]
fn start_load_over_capacity_is_route_level() {
    let mut p = five();
    p.vehicles[0].capacity.crates = 15;
    let r = evaluate_route(&p, "A", &stops(&["J1", "J2"]), &ShiftState::default());
    assert_eq!(
        r.violations,
        vec![Violation::CapacityExceeded {
            dimension: "crates".into(),
            excess: 5
        }]
    );
}

#[test]
fn two_trips_capacity_per_trip_reload_time_fixed_cost_once() {
    let mut p = five();
    p.vehicles[0].capacity.crates = 15;
    let items = vec![RouteItem::stop("J1"), RouteItem::Reload, RouteItem::stop("J2")];
    let r = evaluate_route(&p, "A", &items, &ShiftState::default());
    assert_eq!(r.violation_count(), 0);
    assert_eq!(r.trips, 2);
    let reload = &r.activities[1];
    assert_eq!(reload.kind, ActivityKind::Reload);
    assert_eq!(reload.arrival, H6 + 1500);
    assert_eq!(reload.end, H6 + 1500 + 900);
    assert_eq!(reload.load_after.crates, 10);
    assert_eq!(r.activities[2].trip, 1);
    assert_eq!(r.back, H6 + 1500 + 900 + 1200 + 300 + 1200);
    assert_eq!(r.reload_s, 900);
    assert_eq!(r.distance_m, 30_000);
    // 100 fixed + 30 km + 85 min × 36 €/h
    assert!((r.cost - (100.0 + 30.0 + 5100.0 / 3600.0 * 36.0)).abs() < 1e-9);
}

#[test]
fn trailing_reload_has_zero_duration() {
    let p = five();
    let items = vec![RouteItem::stop("J1"), RouteItem::Reload];
    let r = evaluate_route(&p, "A", &items, &ShiftState::default());
    assert_eq!(r.activities[1].end, r.activities[1].start);
    assert_eq!(r.back, H6 + 1500);
    assert_eq!(r.trips, 1);
    assert_eq!(r.legs.len(), 2);
}

#[test]
fn driving_limit_exceeded_without_break() {
    let mut p = five();
    p.rules.max_continuous_driving = 1300;
    let r = evaluate_route(&p, "A", &stops(&["J2", "J1"]), &ShiftState::default());
    assert_eq!(
        r.activities[1].violations,
        vec![Violation::DrivingLimitExceeded { over_s: 500 }]
    );
    assert!(r.violations.is_empty(), "already reported in this driving period");
    assert_eq!(r.max_drive_since_break_s, 2400);
}

#[test]
fn break_resets_the_counter() {
    let mut p = five();
    p.rules.max_continuous_driving = 1300;
    let items = vec![RouteItem::stop("J2"), RouteItem::Break, RouteItem::stop("J1")];
    let r = evaluate_route(&p, "A", &items, &ShiftState::default());
    assert_eq!(r.violation_count(), 0);
    assert_eq!(
        r.activities[1].end - r.activities[1].start,
        p.rules.break_duration
    );
    assert_eq!(r.activities[2].drive_since_break_s, 600);
    assert_eq!(r.break_s, 2700);
}

#[test]
fn place_breaks_inserts_one_break_at_latest_legal_position() {
    let mut p = five();
    p.rules.max_continuous_driving = 1300;
    let out = place_breaks(&p, "A", &stops(&["J2", "J1"]), &ShiftState::default());
    assert_eq!(
        out,
        vec![RouteItem::stop("J2"), RouteItem::Break, RouteItem::stop("J1")]
    );
    // idempotent
    assert_eq!(place_breaks(&p, "A", &out, &ShiftState::default()), out);
}

#[test]
fn place_breaks_removes_unneeded_breaks() {
    let p = five();
    let items = vec![RouteItem::stop("J1"), RouteItem::Break, RouteItem::stop("J2")];
    assert_eq!(
        place_breaks(&p, "A", &items, &ShiftState::default()),
        stops(&["J1", "J2"])
    );
}

#[test]
fn return_leg_drive_violation_is_route_level() {
    let mut p = five();
    p.rules.max_continuous_driving = 1300;
    let r = evaluate_route(&p, "A", &stops(&["J1", "J2"]), &ShiftState::default());
    assert_eq!(
        r.violations,
        vec![Violation::DrivingLimitExceeded { over_s: 1100 }]
    );
    let out = place_breaks(&p, "A", &stops(&["J1", "J2"]), &ShiftState::default());
    assert_eq!(
        out,
        vec![RouteItem::stop("J1"), RouteItem::stop("J2"), RouteItem::Break]
    );
}

#[test]
fn thaw_rule_delays_first_unlocked_activity() {
    let p = five();
    let mut shift = ShiftState {
        frozen_at: Some(30_000),
        ..ShiftState::default()
    };
    shift.locked.insert("A".into(), stops(&["J1"]));
    let r = evaluate_route(&p, "A", &stops(&["J1", "J2"]), &shift);
    assert_eq!(r.depart, H6, "a vehicle with a prefix keeps its departure");
    assert!(r.activities[0].locked);
    assert!(!r.activities[1].locked);
    assert_eq!(r.activities[1].arrival, 30_600);
    assert_eq!(r.activities[1].wait, 30_000 - (H6 + 900));
    assert_eq!(r.activities[1].start, 30_600);
}

#[test]
fn frozen_without_prefix_departs_no_earlier_than_freeze() {
    let p = five();
    let shift = ShiftState {
        frozen_at: Some(30_000),
        ..ShiftState::default()
    };
    let r = evaluate_route(&p, "A", &stops(&["J1"]), &shift);
    assert_eq!(r.depart, 30_000);
}

#[test]
fn disabled_vehicle_has_no_return_leg() {
    let p = five();
    let mut shift = ShiftState {
        frozen_at: Some(22_300),
        ..ShiftState::default()
    };
    shift.locked.insert("A".into(), stops(&["J1"]));
    shift.disabled.insert("A".into(), 22_300);
    let r = evaluate_route(&p, "A", &stops(&["J1"]), &shift);
    assert_eq!(r.legs.len(), 1);
    assert_eq!(r.back, H6 + 900);
    assert_eq!(r.disabled_at, Some(22_300));
    assert!(r.violations.is_empty());
}

#[test]
fn co2_and_cost_per_stop_totals() {
    let p = five();
    let plan = with_unassigned(plan_a(stops(&["J1", "J2"])), &p);
    let e = evaluate(&p, &plan, &ShiftState::default());
    assert_eq!(e.kpis.stops_assigned, 2);
    assert!((e.kpis.cost_per_stop - 75.0).abs() < 1e-9);
    assert!((e.kpis.co2_kg - 10.0).abs() < 1e-9);
    assert_eq!(e.kpis.total_distance_m, 20_000);
    assert_eq!(e.kpis.unassigned_count, 2);
    assert_eq!(e.kpis.trip_count, 1);
    assert_eq!(e.kpis.vehicles_available, 1);
}

#[test]
fn sequence_numbers_count_stops_only() {
    let p = five();
    let items = vec![RouteItem::stop("J1"), RouteItem::Reload, RouteItem::stop("J2")];
    let r = evaluate_route(&p, "A", &items, &ShiftState::default());
    assert_eq!(
        r.activities[2].kind,
        ActivityKind::Stop {
            job_id: "J2".into(),
            seq: 2
        }
    );
}
