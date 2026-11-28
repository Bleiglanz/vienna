#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![allow(clippy::many_single_char_names, clippy::assert_is_empty)] // short names and plain asserts keep hand-computed tests readable
//! 300 random valid plans on a random 12-location problem (S1.7).

use vrp_domain::rng::SplitMix64;
use vrp_domain::testkit::{random_plan, random_problem};
use vrp_domain::{RouteItem, ShiftState, evaluate, freeze, place_breaks};

#[test]
fn random_plans_evaluate_consistently() {
    let mut rng = SplitMix64::new(42);
    let p = random_problem(&mut rng, 12, 4);
    for n in 0..300 {
        let plan = random_plan(&mut rng, &p);
        plan.validate(&p)
            .unwrap_or_else(|e| panic!("plan {n} invalid: {e}"));
        let e = evaluate(&p, &plan, &ShiftState::default());
        let used: Vec<_> = e.routes.iter().filter(|r| r.used).collect();
        let cost: f64 = used.iter().map(|r| r.cost).sum();
        assert!((e.kpis.total_cost - cost).abs() < 1e-6);
        assert_eq!(
            e.kpis.total_distance_m,
            used.iter().map(|r| r.distance_m).sum::<i32>()
        );
        assert_eq!(
            e.kpis.violation_count as usize,
            e.routes
                .iter()
                .map(vrp_domain::EvaluatedRoute::violation_count)
                .sum::<usize>()
        );
        assert_eq!(e.kpis.total_wait_s, used.iter().map(|r| r.waiting_s).sum::<i32>());
        assert_eq!(e.kpis.vehicles_used as usize, used.len());
        for r in &plan.routes {
            let once = place_breaks(&p, &r.vehicle_id, &r.items, &ShiftState::default());
            let twice = place_breaks(&p, &r.vehicle_id, &once, &ShiftState::default());
            assert_eq!(once, twice, "place_breaks must be idempotent (plan {n})");
            assert!(once.iter().filter(|i| **i == RouteItem::Break).count() <= 2);
        }
    }
}

#[test]
fn place_breaks_never_touches_a_locked_prefix() {
    let mut rng = SplitMix64::new(7);
    let p = random_problem(&mut rng, 12, 4);
    for _ in 0..100 {
        let plan = random_plan(&mut rng, &p);
        let at = rng.range_i32(7 * 3600, 12 * 3600);
        let Ok((frozen, shift)) = freeze(&p, &plan, &ShiftState::default(), at, None) else {
            continue;
        };
        for r in &frozen.routes {
            let prefix = shift.locked.get(&r.vehicle_id).cloned().unwrap_or_default();
            let out = place_breaks(&p, &r.vehicle_id, &r.items, &shift);
            assert_eq!(&out[..prefix.len()], &prefix[..]);
            assert_eq!(out, place_breaks(&p, &r.vehicle_id, &out, &shift));
        }
        vrp_domain::check_constraints(&p, &frozen, &shift).unwrap();
    }
}
