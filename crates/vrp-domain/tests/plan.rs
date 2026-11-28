#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![allow(clippy::many_single_char_names, clippy::assert_is_empty)] // short names and plain asserts keep hand-computed tests readable
//! `validate`, `normalize` and edit operations.

use vrp_domain::testkit::{five, route, stops, vehicle};
use vrp_domain::{
    DomainError, EditOp, ItemRef, Plan, Problem, Profile, RouteItem, ShiftState, apply_edit, freeze,
};

fn two() -> (Problem, Plan) {
    let mut p = five();
    p.vehicles.push(vehicle("B", Profile::Van));
    let plan = Plan {
        routes: vec![route("A", stops(&["J1", "J2"])), route("B", stops(&["J3"]))],
        unassigned: vec!["J4".into()],
    };
    (p, plan)
}

#[test]
fn valid_plan_passes() {
    let (p, plan) = two();
    plan.validate(&p).unwrap();
}

#[test]
fn duplicate_job_rejected() {
    let (p, mut plan) = two();
    plan.unassigned.push("J1".into());
    assert!(matches!(plan.validate(&p), Err(DomainError::InvalidPlan(_))));
}

#[test]
fn missing_job_rejected() {
    let (p, mut plan) = two();
    plan.unassigned.clear();
    assert!(plan.validate(&p).is_err());
}

#[test]
fn unknown_job_rejected() {
    let (p, mut plan) = two();
    plan.unassigned.push("X9".into());
    assert!(matches!(plan.validate(&p), Err(DomainError::UnknownJob(_))));
}

#[test]
fn wrong_route_order_rejected() {
    let (p, mut plan) = two();
    plan.routes.swap(0, 1);
    assert!(plan.validate(&p).is_err());
}

#[test]
fn leading_reload_rejected() {
    let (p, mut plan) = two();
    plan.routes[0].items.insert(0, RouteItem::Reload);
    assert!(plan.validate(&p).is_err());
}

#[test]
fn adjacent_reloads_rejected() {
    let (p, mut plan) = two();
    plan.routes[0].items = vec![
        RouteItem::stop("J1"),
        RouteItem::Reload,
        RouteItem::Reload,
        RouteItem::stop("J2"),
    ];
    assert!(plan.validate(&p).is_err());
}

#[test]
fn too_many_trips_rejected() {
    let (mut p, mut plan) = two();
    p.vehicles[0].max_trips = 1;
    plan.routes[0].items = vec![RouteItem::stop("J1"), RouteItem::Reload, RouteItem::stop("J2")];
    assert!(plan.validate(&p).is_err());
    // a trailing reload does not count as a trip
    plan.routes[0].items = vec![RouteItem::stop("J1"), RouteItem::stop("J2"), RouteItem::Reload];
    plan.validate(&p).unwrap();
}

#[test]
fn three_breaks_rejected() {
    let (p, mut plan) = two();
    plan.routes[0].items = vec![
        RouteItem::Break,
        RouteItem::stop("J1"),
        RouteItem::Break,
        RouteItem::stop("J2"),
        RouteItem::Break,
    ];
    assert!(plan.validate(&p).is_err());
}

#[test]
fn normalize_removes_trailing_reload_unless_locked() {
    let (p, mut plan) = two();
    plan.routes[0].items = vec![RouteItem::stop("J1"), RouteItem::stop("J2"), RouteItem::Reload];
    let mut a = plan.clone();
    a.normalize(&ShiftState::default());
    assert_eq!(a.routes[0].items, stops(&["J1", "J2"]));
    let mut shift = ShiftState::default();
    shift.locked.insert("A".into(), plan.routes[0].items.clone());
    let mut b = plan;
    b.normalize(&shift);
    assert_eq!(b.routes[0].items.len(), 3);
    b.validate(&p).unwrap();
}

#[test]
fn normalize_removes_duplicate_and_leading_reloads() {
    let (_, mut plan) = two();
    plan.routes[0].items = vec![
        RouteItem::Reload,
        RouteItem::stop("J1"),
        RouteItem::Reload,
        RouteItem::Break,
        RouteItem::Reload,
        RouteItem::stop("J2"),
    ];
    plan.normalize(&ShiftState::default());
    assert_eq!(
        plan.routes[0].items,
        vec![
            RouteItem::stop("J1"),
            RouteItem::Reload,
            RouteItem::Break,
            RouteItem::stop("J2")
        ]
    );
}

fn mv(from_v: Option<&str>, from_i: u32, to_v: Option<&str>, to_i: u32, new_trip: bool) -> EditOp {
    EditOp::MoveItem {
        from: ItemRef {
            vehicle_id: from_v.map(str::to_owned),
            index: from_i,
        },
        to_vehicle_id: to_v.map(str::to_owned),
        to_index: to_i,
        to_new_trip: new_trip,
    }
}

#[test]
fn move_within_tour_both_directions_index_after_removal() {
    let (p, mut plan) = two();
    plan.routes[0].items = stops(&["J1", "J2", "J4"]);
    plan.unassigned.clear();
    let s = ShiftState::default();
    // forward: J1 to the end — index counted after removal (len 2)
    let (a, _, l) = apply_edit(&p, &plan, &s, &mv(Some("A"), 0, Some("A"), 2, false)).unwrap();
    assert_eq!(a.routes[0].items, stops(&["J2", "J4", "J1"]));
    assert_eq!(l.key, "move");
    // backward: J4 to the front
    let (b, _, _) = apply_edit(&p, &plan, &s, &mv(Some("A"), 2, Some("A"), 0, false)).unwrap();
    assert_eq!(b.routes[0].items, stops(&["J4", "J1", "J2"]));
}

#[test]
fn move_across_and_to_pool_and_new_trip() {
    let (p, plan) = two();
    let s = ShiftState::default();
    let (a, _, _) = apply_edit(&p, &plan, &s, &mv(Some("A"), 0, Some("B"), 1, false)).unwrap();
    assert_eq!(a.routes[1].items, stops(&["J3", "J1"]));
    let (b, _, l) = apply_edit(&p, &plan, &s, &mv(Some("A"), 1, None, 0, false)).unwrap();
    assert_eq!(b.unassigned, vec!["J4".to_owned(), "J2".to_owned()]);
    assert_eq!(l.key, "unassign");
    let (c, _, l) = apply_edit(&p, &plan, &s, &mv(None, 0, Some("B"), 0, true)).unwrap();
    assert_eq!(
        c.routes[1].items,
        vec![RouteItem::stop("J3"), RouteItem::Reload, RouteItem::stop("J4")]
    );
    assert_eq!(l.key, "new_trip");
}

#[test]
fn break_cannot_leave_its_tour() {
    let (p, mut plan) = two();
    plan.routes[0].items.insert(1, RouteItem::Break);
    let s = ShiftState::default();
    assert!(matches!(
        apply_edit(&p, &plan, &s, &mv(Some("A"), 1, Some("B"), 0, false)),
        Err(DomainError::InvalidEdit(_))
    ));
    let (ok, _, _) = apply_edit(&p, &plan, &s, &mv(Some("A"), 1, Some("A"), 2, false)).unwrap();
    assert_eq!(
        ok.routes[0].items,
        vec![RouteItem::stop("J1"), RouteItem::stop("J2"), RouteItem::Break]
    );
}

#[test]
fn pinned_job_cannot_move_and_unpin_frees_it() {
    let (p, plan) = two();
    let (plan, s, _) = apply_edit(
        &p,
        &plan,
        &ShiftState::default(),
        &EditOp::Pin { job_id: "J1".into() },
    )
    .unwrap();
    let err = apply_edit(&p, &plan, &s, &mv(Some("A"), 0, Some("B"), 0, false)).unwrap_err();
    assert!(matches!(err, DomainError::Constraint(ref c) if c.rule == "K5"));
    let (plan, s, _) = apply_edit(&p, &plan, &s, &EditOp::Unpin { job_id: "J1".into() }).unwrap();
    apply_edit(&p, &plan, &s, &mv(Some("A"), 0, Some("B"), 0, false)).unwrap();
    assert!(
        apply_edit(&p, &plan, &s, &EditOp::Pin { job_id: "J4".into() }).is_err(),
        "unassigned"
    );
}

#[test]
fn locked_stop_cannot_be_moved() {
    let (p, plan) = two();
    let (plan, s) = freeze(&p, &plan, &ShiftState::default(), 22_300, None).unwrap();
    let err = apply_edit(&p, &plan, &s, &mv(Some("A"), 0, Some("B"), 0, false)).unwrap_err();
    assert!(matches!(err, DomainError::Constraint(ref c) if c.rule == "K1"));
}

#[test]
fn insert_and_remove_break_and_reload() {
    let (p, plan) = two();
    let s = ShiftState::default();
    let (a, _, _) = apply_edit(
        &p,
        &plan,
        &s,
        &EditOp::InsertBreak {
            vehicle_id: "A".into(),
            index: 1,
        },
    )
    .unwrap();
    assert_eq!(a.routes[0].items[1], RouteItem::Break);
    let (b, _, _) = apply_edit(
        &p,
        &a,
        &s,
        &EditOp::RemoveItem {
            vehicle_id: "A".into(),
            index: 1,
        },
    )
    .unwrap();
    assert_eq!(b.routes[0].items, stops(&["J1", "J2"]));
    let (c, _, _) = apply_edit(
        &p,
        &b,
        &s,
        &EditOp::InsertReload {
            vehicle_id: "A".into(),
            index: 1,
        },
    )
    .unwrap();
    assert_eq!(
        c.routes[0].items,
        vec![RouteItem::stop("J1"), RouteItem::Reload, RouteItem::stop("J2")]
    );
    assert!(
        apply_edit(
            &p,
            &c,
            &s,
            &EditOp::RemoveItem {
                vehicle_id: "A".into(),
                index: 0
            }
        )
        .is_err()
    );
    // a reload at the end is normalised away
    let (d, _, _) = apply_edit(
        &p,
        &b,
        &s,
        &EditOp::InsertReload {
            vehicle_id: "A".into(),
            index: 9,
        },
    )
    .unwrap();
    assert_eq!(d.routes[0].items, stops(&["J1", "J2"]));
}

#[test]
fn auto_breaks_places_breaks() {
    let (mut p, plan) = two();
    p.rules.max_continuous_driving = 1300;
    let mut plan = plan;
    plan.routes[0].items = stops(&["J2", "J1"]);
    let (a, _, l) = apply_edit(
        &p,
        &plan,
        &ShiftState::default(),
        &EditOp::AutoBreaks {
            vehicle_id: "A".into(),
        },
    )
    .unwrap();
    assert_eq!(
        a.routes[0].items,
        vec![RouteItem::stop("J2"), RouteItem::Break, RouteItem::stop("J1")]
    );
    assert_eq!(l.key, "break_added");
}
