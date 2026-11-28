//! Synthetic problems for unit tests in this and other crates.
//!
//! `five()` has locations 0 (depot) … 4 with symmetric durations of
//! `600 s × |i − j|` and distances of `5 km × |i − j|`, so every number is computable by hand.

use crate::rng::SplitMix64;
use crate::types::{
    Depot, DrivingRules, GeoPoint, Job, JobKind, JobOrigin, LoadVector, Location, Matrix, PerProfile, Plan,
    Problem, Profile, RouteItem, RoutePlan, SnappedPoint, TimeWindow, Vehicle,
};

pub fn location(lat: f64, lon: f64) -> Location {
    let sp = SnappedPoint {
        node: 0,
        point: GeoPoint { lat, lon },
        offset_m: 0.0,
    };
    Location {
        requested: GeoPoint { lat, lon },
        snapped: PerProfile { truck: sp, van: sp },
    }
}

pub fn vehicle(id: &str, profile: Profile) -> Vehicle {
    Vehicle {
        id: id.to_owned(),
        label: id.to_owned(),
        profile,
        depot_id: "D".to_owned(),
        shift: TimeWindow {
            start: 6 * 3600,
            end: 16 * 3600,
        },
        capacity: LoadVector::new(1000, 100, 4),
        skills: vec!["tail_lift".to_owned()],
        fixed_cost: 100.0,
        cost_per_km: 1.0,
        cost_per_hour: 36.0,
        co2_g_per_km: 500,
        reload_duration: 900,
        max_trips: 3,
        color_index: 0,
    }
}

pub fn job(id: &str, location: u32, crates: i32) -> Job {
    Job {
        id: id.to_owned(),
        customer_name: format!("Customer {id}"),
        kind: JobKind::Gastro,
        origin: JobOrigin::Scheduled,
        district: 1,
        location,
        time_window: TimeWindow {
            start: 6 * 3600,
            end: 15 * 3600,
        },
        service_duration: 300,
        delivery: LoadVector::new(crates * 10, crates, 0),
        pickup_empties: LoadVector::ZERO,
        required_skills: Vec::new(),
    }
}

fn matrix_from(n: usize, dur: impl Fn(usize, usize) -> i32, dist: impl Fn(usize, usize) -> i32) -> Matrix {
    let d: Vec<Vec<i32>> = (0..n).map(|i| (0..n).map(|j| dur(i, j)).collect()).collect();
    let m: Vec<Vec<i32>> = (0..n).map(|i| (0..n).map(|j| dist(i, j)).collect()).collect();
    Matrix {
        durations_s: PerProfile {
            truck: d.clone(),
            van: d,
        },
        distances_m: PerProfile {
            truck: m.clone(),
            van: m,
        },
    }
}

/// Depot at 0, jobs `J1`…`J4` at locations 1…4 with 10 crates each, one vehicle `A`.
pub fn five() -> Problem {
    let n = 5;
    #[allow(clippy::cast_possible_wrap, clippy::cast_possible_truncation)] // tiny indices
    let gap = |i: usize, j: usize| (i as i32 - j as i32).abs();
    Problem {
        scenario_id: "test".into(),
        graph_version: "test".into(),
        rules: DrivingRules::default(),
        locations: (0..n)
            .map(|i| location(48.2, 16.3 + 0.01 * f64::from(u8::try_from(i).unwrap_or(0))))
            .collect(),
        depots: vec![Depot {
            id: "D".into(),
            name: "Depot".into(),
            location: 0,
        }],
        matrix: matrix_from(n, |i, j| 600 * gap(i, j), |i, j| 5000 * gap(i, j)),
        vehicles: vec![vehicle("A", Profile::Truck)],
        jobs: (1..n)
            .map(|i| job(&format!("J{i}"), u32::try_from(i).unwrap_or(0), 10))
            .collect(),
    }
}

pub fn route(vehicle_id: &str, items: Vec<RouteItem>) -> RoutePlan {
    RoutePlan {
        vehicle_id: vehicle_id.to_owned(),
        items,
    }
}

pub fn stops(ids: &[&str]) -> Vec<RouteItem> {
    ids.iter().map(|i| RouteItem::stop(*i)).collect()
}

/// A random problem with `n_loc` locations (location 0 = depot), `n_veh` vehicles and one
/// job per non-depot location. Durations and distances are random but finite.
pub fn random_problem(rng: &mut SplitMix64, n_loc: usize, n_veh: usize) -> Problem {
    let dur: Vec<Vec<i32>> = (0..n_loc)
        .map(|i| {
            (0..n_loc)
                .map(|j| if i == j { 0 } else { rng.range_i32(120, 3000) })
                .collect()
        })
        .collect();
    let dist: Vec<Vec<i32>> = dur.iter().map(|r| r.iter().map(|d| d * 9).collect()).collect();
    let mut vehicles = Vec::new();
    for v in 0..n_veh {
        let mut veh = vehicle(
            &format!("V{v}"),
            if v % 2 == 0 { Profile::Truck } else { Profile::Van },
        );
        veh.capacity = LoadVector::new(
            rng.range_i32(200, 1200),
            rng.range_i32(20, 80),
            rng.range_i32(1, 4),
        );
        veh.color_index = u8::try_from(v % 6).unwrap_or(0);
        vehicles.push(veh);
    }
    let jobs = (1..n_loc)
        .map(|i| {
            let mut j = job(
                &format!("J{i:02}"),
                u32::try_from(i).unwrap_or(0),
                rng.range_i32(1, 30),
            );
            j.pickup_empties = LoadVector::new(rng.range_i32(0, 50), rng.range_i32(0, 10), 0);
            let s = rng.range_i32(6 * 3600, 12 * 3600);
            j.time_window = TimeWindow {
                start: s,
                end: s + rng.range_i32(600, 4 * 3600),
            };
            if rng.below(4) == 0 {
                j.required_skills = vec!["chilled_2_6c".into()];
            }
            j
        })
        .collect();
    Problem {
        scenario_id: "random".into(),
        graph_version: "test".into(),
        rules: DrivingRules {
            max_continuous_driving: 3 * 3600,
            break_duration: 1800,
        },
        locations: (0..n_loc).map(|_| location(48.2, 16.3)).collect(),
        depots: vec![Depot {
            id: "D".into(),
            name: "Depot".into(),
            location: 0,
        }],
        matrix: Matrix {
            durations_s: PerProfile {
                truck: dur.clone(),
                van: dur,
            },
            distances_m: PerProfile {
                truck: dist.clone(),
                van: dist,
            },
        },
        vehicles,
        jobs,
    }
}

/// A random valid plan for `p`: jobs dealt to vehicles, random reloads and breaks.
pub fn random_plan(rng: &mut SplitMix64, p: &Problem) -> Plan {
    let mut routes: Vec<RoutePlan> = p
        .vehicles
        .iter()
        .map(|v| RoutePlan {
            vehicle_id: v.id.clone(),
            items: Vec::new(),
        })
        .collect();
    let mut unassigned = Vec::new();
    let mut order: Vec<usize> = (0..p.jobs.len()).collect();
    rng.shuffle(&mut order);
    for j in order {
        let id = p.jobs[j].id.clone();
        let v = rng.below(p.vehicles.len() + 1);
        if v == p.vehicles.len() {
            unassigned.push(id);
            continue;
        }
        let r = &mut routes[v].items;
        let trips = crate::plan::trip_count(r);
        if !r.is_empty()
            && r.last() != Some(&RouteItem::Reload)
            && trips < usize::from(p.vehicles[v].max_trips)
            && rng.below(4) == 0
        {
            r.push(RouteItem::Reload);
        }
        let breaks = r.iter().filter(|i| **i == RouteItem::Break).count();
        if !r.is_empty() && breaks < 2 && rng.below(6) == 0 {
            r.push(RouteItem::Break);
        }
        r.push(RouteItem::stop(id));
    }
    Plan { routes, unassigned }
}
