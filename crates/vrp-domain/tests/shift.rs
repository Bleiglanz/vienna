#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![allow(clippy::many_single_char_names, clippy::assert_is_empty)] // short names and plain asserts keep hand-computed tests readable
//! Freeze cases 1–5 and constraints K1–K5 (§5.3).
//!
//! Plan: A = [J1, J2] (J1 22200–22500, J2 23100–23400, back 24600),
//!       B = [J3, J4] (J3 23400–23700, J4 24300–24600, back 27000).

use vrp_domain::testkit::{five, route, stops, vehicle};
use vrp_domain::{
    ConstraintError, DomainError, Plan, Problem, Profile, RouteItem, ShiftState, check_constraints, freeze,
};

fn setup() -> (Problem, Plan) {
    let mut p = five();
    p.vehicles.push(vehicle("B", Profile::Van));
    let plan = Plan {
        routes: vec![route("A", stops(&["J1", "J2"])), route("B", stops(&["J3", "J4"]))],
        unassigned: vec![],
    };
    (p, plan)
}

fn rule(r: Result<(), ConstraintError>) -> String {
    r.expect_err("expected a constraint error").rule
}

#[test]
fn case1_finished_vehicle_gets_reload_and_full_prefix() {
    let (p, plan) = setup();
    let (plan2, s) = freeze(&p, &plan, &ShiftState::default(), 25_000, None).unwrap();
    assert_eq!(
        plan2.routes[0].items,
        vec![RouteItem::stop("J1"), RouteItem::stop("J2"), RouteItem::Reload]
    );
    assert_eq!(s.locked["A"], plan2.routes[0].items);
    // B is driving home after J4: everything locked, no reload appended
    assert_eq!(s.locked["B"], stops(&["J3", "J4"]));
    assert_eq!(s.frozen_at, Some(25_000));
    check_constraints(&p, &plan2, &s).unwrap();
}

#[test]
fn case2_not_departed_keeps_prefix() {
    let (mut p, plan) = setup();
    p.jobs[2].time_window.start = 30_000; // B departs at 28_200
    let (_, s) = freeze(&p, &plan, &ShiftState::default(), 25_000, None).unwrap();
    assert!(!s.locked.contains_key("B"));
}

#[test]
fn case3_on_road_in_service_and_en_route() {
    let (p, plan) = setup();
    // 22300: A is serving J1
    let (_, s) = freeze(&p, &plan, &ShiftState::default(), 22_300, None).unwrap();
    assert_eq!(s.locked["A"], stops(&["J1"]));
    // 22600: A drives to J2 — the target is locked too
    let (_, s) = freeze(&p, &plan, &ShiftState::default(), 22_600, None).unwrap();
    assert_eq!(s.locked["A"], stops(&["J1", "J2"]));
    // B drives to J3 at 22300
    let (_, s) = freeze(&p, &plan, &ShiftState::default(), 22_300, None).unwrap();
    assert_eq!(s.locked["B"], stops(&["J3"]));
}

#[test]
fn case4_breakdown_unassigns_remaining_stops() {
    let (p, plan) = setup();
    let (plan2, s) = freeze(&p, &plan, &ShiftState::default(), 22_300, Some("A")).unwrap();
    assert_eq!(plan2.routes[0].items, stops(&["J1"]));
    assert_eq!(plan2.unassigned, vec!["J2".to_owned()]);
    assert_eq!(s.disabled.get("A"), Some(&22_300));
    assert_eq!(s.locked["A"], stops(&["J1"]));
    assert!(!s.onboard.values().any(|v| v == "A"));
    check_constraints(&p, &plan2, &s).unwrap();
}

#[test]
fn case5_onboard_goods() {
    let (p, plan) = setup();
    let (_, s) = freeze(&p, &plan, &ShiftState::default(), 22_300, None).unwrap();
    assert_eq!(s.onboard.get("J2").map(String::as_str), Some("A"));
    assert_eq!(s.onboard.get("J4").map(String::as_str), Some("B"));
    assert!(!s.onboard.contains_key("J1"));
}

#[test]
fn freezing_twice_only_grows_prefixes() {
    let (p, plan) = setup();
    let (plan1, s1) = freeze(&p, &plan, &ShiftState::default(), 22_300, None).unwrap();
    let (_, s2) = freeze(&p, &plan1, &s1, 22_600, None).unwrap();
    for (v, pre) in &s1.locked {
        assert!(s2.locked[v].len() >= pre.len());
        assert_eq!(&s2.locked[v][..pre.len()], &pre[..]);
    }
    assert_eq!(s2.locked["A"], stops(&["J1", "J2"]));
    assert!(!s2.onboard.contains_key("J2"), "now locked, no longer on board");
}

#[test]
fn freezing_earlier_is_rejected() {
    let (p, plan) = setup();
    let (plan1, s1) = freeze(&p, &plan, &ShiftState::default(), 22_600, None).unwrap();
    let err = freeze(&p, &plan1, &s1, 22_300, None).unwrap_err();
    assert!(matches!(err, DomainError::InvalidFreeze(_)));
    assert!(
        freeze(&p, &plan, &ShiftState::default(), 1000, None).is_err(),
        "outside the shift span"
    );
}

#[test]
fn k1_locked_prefix_must_stay() {
    let (p, plan) = setup();
    let (plan1, s) = freeze(&p, &plan, &ShiftState::default(), 22_300, None).unwrap();
    let mut bad = plan1;
    bad.routes[0].items = stops(&["J2"]);
    bad.routes[1].items = stops(&["J3", "J1", "J4"]);
    assert_eq!(rule(check_constraints(&p, &bad, &s)), "K1");
}

#[test]
fn k2_disabled_vehicle_equals_prefix() {
    let (p, plan) = setup();
    let (plan1, s) = freeze(&p, &plan, &ShiftState::default(), 22_300, Some("A")).unwrap();
    let mut bad = plan1;
    bad.unassigned.clear();
    bad.routes[0].items.push(RouteItem::stop("J2"));
    assert_eq!(rule(check_constraints(&p, &bad, &s)), "K2");
}

#[test]
fn k3_onboard_job_stays_on_its_trip() {
    let (p, plan) = setup();
    let (plan1, s) = freeze(&p, &plan, &ShiftState::default(), 22_300, None).unwrap();
    let mut other_vehicle = plan1.clone();
    other_vehicle.routes[0].items = stops(&["J1"]);
    other_vehicle.routes[1].items = stops(&["J3", "J4", "J2"]);
    assert_eq!(rule(check_constraints(&p, &other_vehicle, &s)), "K3");
    let mut later_trip = plan1;
    later_trip.routes[0].items = vec![RouteItem::stop("J1"), RouteItem::Reload, RouteItem::stop("J2")];
    assert_eq!(rule(check_constraints(&p, &later_trip, &s)), "K3");
}

#[test]
fn k4_fresh_goods_need_a_trip_from_the_depot() {
    let (p, plan) = setup();
    // B breaks down before reaching J3: J3 and J4 become fresh deliveries.
    let (plan1, s) = freeze(&p, &plan, &ShiftState::default(), 22_300, Some("B")).unwrap();
    assert_eq!(plan1.unassigned, vec!["J3".to_owned(), "J4".to_owned()]);
    let mut current_trip = plan1.clone();
    current_trip.unassigned = vec!["J4".into()];
    current_trip.routes[0].items = stops(&["J1", "J3", "J2"]);
    assert_eq!(rule(check_constraints(&p, &current_trip, &s)), "K4");
    let mut new_trip = plan1;
    new_trip.unassigned = vec!["J4".into()];
    new_trip.routes[0].items = vec![
        RouteItem::stop("J1"),
        RouteItem::stop("J2"),
        RouteItem::Reload,
        RouteItem::stop("J3"),
    ];
    check_constraints(&p, &new_trip, &s).unwrap();
}

#[test]
fn k4_pure_pickup_may_join_the_current_trip() {
    let (mut p, plan) = setup();
    p.jobs[2].delivery = vrp_domain::LoadVector::ZERO;
    p.jobs[2].pickup_empties = vrp_domain::LoadVector::new(30, 10, 0);
    let (plan1, s) = freeze(&p, &plan, &ShiftState::default(), 22_300, Some("B")).unwrap();
    let mut ok = plan1;
    ok.unassigned = vec!["J4".into()];
    ok.routes[0].items = stops(&["J1", "J3", "J2"]);
    check_constraints(&p, &ok, &s).unwrap();
}

#[test]
fn k5_pinned_job_stays_on_its_vehicle() {
    let (p, plan) = setup();
    let mut s = ShiftState::default();
    s.pinned.insert("J1".into(), "A".into());
    check_constraints(&p, &plan, &s).unwrap();
    let mut moved = plan.clone();
    moved.routes[0].items = stops(&["J2"]);
    moved.routes[1].items = stops(&["J1", "J3", "J4"]);
    assert_eq!(rule(check_constraints(&p, &moved, &s)), "K5");
    let mut unassigned = plan;
    unassigned.routes[0].items = stops(&["J2"]);
    unassigned.unassigned = vec!["J1".into()];
    assert_eq!(rule(check_constraints(&p, &unassigned, &s)), "K5");
}
