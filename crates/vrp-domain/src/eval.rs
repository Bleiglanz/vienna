//! `evaluate()` — §5.2. The single source of truth for times, loads, costs and violations.
//!
//! The public functions take string-keyed plans; internally everything runs on
//! [`It`] (job indices) so the local search can call the same code without allocating.

use std::collections::HashMap;

use crate::shift::ShiftState;
use crate::types::{
    Activity, ActivityKind, Cost, EvaluatedPlan, EvaluatedRoute, Job, Kpis, Leg, LoadVector, Plan, Problem,
    RouteItem, Seconds, Vehicle, Violation,
};

/// Index-based route item.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum It {
    Stop(usize),
    Break,
    Reload,
}

/// Id → index lookups for one problem.
#[derive(Clone, Debug)]
pub struct Lookup {
    pub jobs: HashMap<String, usize>,
    pub vehicles: HashMap<String, usize>,
    /// Depot location per vehicle index.
    pub depot_loc: Vec<usize>,
}

impl Lookup {
    pub fn new(p: &Problem) -> Self {
        let jobs = p
            .jobs
            .iter()
            .enumerate()
            .map(|(i, j)| (j.id.clone(), i))
            .collect();
        let vehicles = p
            .vehicles
            .iter()
            .enumerate()
            .map(|(i, v)| (v.id.clone(), i))
            .collect();
        let depot_loc = p
            .vehicles
            .iter()
            .map(|v| {
                p.depots
                    .iter()
                    .find(|d| d.id == v.depot_id)
                    .map_or(0, |d| d.location as usize)
            })
            .collect();
        Self {
            jobs,
            vehicles,
            depot_loc,
        }
    }

    pub fn to_it(&self, item: &RouteItem) -> Option<It> {
        Some(match item {
            RouteItem::Stop { job_id } => It::Stop(*self.jobs.get(job_id)?),
            RouteItem::Break => It::Break,
            RouteItem::Reload => It::Reload,
        })
    }

    /// Unknown job ids are skipped (callers validate first).
    pub fn to_its(&self, items: &[RouteItem]) -> Vec<It> {
        items.iter().filter_map(|i| self.to_it(i)).collect()
    }
}

pub fn to_route_item(p: &Problem, it: It) -> RouteItem {
    match it {
        It::Stop(j) => RouteItem::Stop {
            job_id: p.jobs[j].id.clone(),
        },
        It::Break => RouteItem::Break,
        It::Reload => RouteItem::Reload,
    }
}

pub fn to_route_items(p: &Problem, its: &[It]) -> Vec<RouteItem> {
    its.iter().map(|&i| to_route_item(p, i)).collect()
}

/// Per-route shift context: locked prefix length, freeze time, breakdown time.
#[derive(Clone, Copy, Debug, Default)]
pub struct RouteCtx {
    pub plen: usize,
    pub frozen_at: Option<Seconds>,
    pub disabled_at: Option<Seconds>,
}

impl RouteCtx {
    pub fn of(shift: &ShiftState, vehicle_id: &str) -> Self {
        Self {
            plen: shift.locked.get(vehicle_id).map_or(0, Vec::len),
            frozen_at: shift.frozen_at,
            disabled_at: shift.disabled.get(vehicle_id).copied(),
        }
    }
}

/// Cheap route result used by search code.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Summary {
    pub used: bool,
    pub cost: Cost,
    pub violations: u32,
    /// late + overrun + over-limit seconds.
    pub penalty_s: i64,
    pub distance_m: i64,
}

impl Summary {
    /// Local-search objective contribution of one route (§5.4).
    #[allow(clippy::cast_precision_loss)] // seconds sums are far below 2^53
    pub fn score(&self) -> f64 {
        self.cost + 5_000.0 * f64::from(self.violations) + self.penalty_s as f64 / 60.0
    }
}

/// Item indices (activity index, or `items.len()` for the return leg) that reported a
/// `DrivingLimitExceeded`, in order.
pub type DriveViolations = Vec<usize>;

fn capacity_violations(load: LoadVector, cap: LoadVector, out: &mut Vec<Violation>) {
    for ((name, l), (_, c)) in load.dims().into_iter().zip(cap.dims()) {
        if l > c {
            out.push(Violation::CapacityExceeded {
                dimension: name.to_owned(),
                excess: l - c,
            });
        }
    }
}

fn penalty_of(v: &Violation) -> i64 {
    match v {
        Violation::LateArrival { late_by_s } => i64::from(*late_by_s),
        Violation::ShiftOverrun { by_s } => i64::from(*by_s),
        Violation::DrivingLimitExceeded { over_s } => i64::from(*over_s),
        Violation::CapacityExceeded { .. } | Violation::MissingSkill { .. } => 0,
    }
}

fn missing_skills(job: &Job, v: &Vehicle, out: &mut Vec<Violation>) {
    for s in &job.required_skills {
        if !v.skills.iter().any(|h| h == s) {
            out.push(Violation::MissingSkill { skill: s.clone() });
        }
    }
}

/// The evaluator core. With `full == false` no activities, legs or strings are built,
/// but `Summary` and the drive-violation positions are identical.
#[allow(clippy::too_many_lines, clippy::many_single_char_names)] // one linear pass mirrors §5.2 and its notation (v, p, d, t)
pub fn eval_core(
    p: &Problem,
    lk: &Lookup,
    vi: usize,
    items: &[It],
    ctx: RouteCtx,
    full: bool,
) -> (Summary, DriveViolations, Option<EvaluatedRoute>) {
    let v = &p.vehicles[vi];
    let empty_route = || EvaluatedRoute {
        vehicle_id: v.id.clone(),
        used: false,
        disabled_at: ctx.disabled_at,
        depart: 0,
        back: 0,
        trips: 0,
        distance_m: 0,
        driving_s: 0,
        waiting_s: 0,
        service_s: 0,
        break_s: 0,
        reload_s: 0,
        max_drive_since_break_s: 0,
        cost: 0.0,
        co2_kg: 0.0,
        start_load: LoadVector::ZERO,
        peak_load: LoadVector::ZERO,
        activities: Vec::new(),
        legs: Vec::new(),
        violations: Vec::new(),
    };

    // 1. Unused.
    let Some(first) = items
        .iter()
        .find_map(|i| if let It::Stop(j) = i { Some(*j) } else { None })
    else {
        return (Summary::default(), Vec::new(), full.then(empty_route));
    };

    let dur = p.matrix.durations_s.get(v.profile);
    let dist = p.matrix.distances_m.get(v.profile);
    let d = lk.depot_loc[vi];
    let rules = p.rules;

    // 2. Trip loads.
    let mut trip_loads = vec![LoadVector::ZERO];
    for it in items {
        match it {
            It::Stop(j) => {
                if let Some(last) = trip_loads.last_mut() {
                    *last = last.add(p.jobs[*j].delivery);
                }
            }
            It::Reload => trip_loads.push(LoadVector::ZERO),
            It::Break => {}
        }
    }

    // 3. Departure.
    let fj = &p.jobs[first];
    let mut depart = v
        .shift
        .start
        .max(fj.time_window.start - dur[d][fj.location as usize]);
    if let Some(t) = ctx.frozen_at
        && ctx.plen == 0
    {
        depart = depart.max(t);
    }
    let mut t = depart;
    let mut loc = d;
    let mut load = trip_loads[0];
    let mut drive: Seconds = 0;
    let mut reported = false;
    let mut trip: usize = 0;

    let mut sum = Summary {
        used: true,
        ..Summary::default()
    };
    let mut drive_viols: DriveViolations = Vec::new();
    let mut route_viols = Vec::new();
    capacity_violations(load, v.capacity, &mut route_viols);

    let mut acts: Vec<Activity> = if full {
        Vec::with_capacity(items.len())
    } else {
        Vec::new()
    };
    let mut legs: Vec<Leg> = if full {
        Vec::with_capacity(items.len() + 1)
    } else {
        Vec::new()
    };
    let (mut driving_s, mut waiting_s, mut service_s, mut break_s, mut reload_s) = (0, 0, 0, 0, 0);
    let mut distance: i64 = 0;
    let mut max_drive = 0;
    let mut peak = load;
    let mut seq = 0u32;
    let mut viols: Vec<Violation> = Vec::new();
    let mut total_viol: u32 = 0;
    let mut penalty: i64 = 0;

    // Leg helper as a macro to keep borrowck simple.
    macro_rules! leg {
        ($to:expr) => {{
            let to: usize = $to;
            let ld = dur[loc][to];
            let dd = dist[loc][to];
            if full {
                legs.push(Leg {
                    from_location: u32::try_from(loc).unwrap_or(u32::MAX),
                    to_location: u32::try_from(to).unwrap_or(u32::MAX),
                    trip: u8::try_from(trip).unwrap_or(u8::MAX),
                    depart: t,
                    arrive: t + ld,
                    distance_m: dd,
                    duration_s: ld,
                });
            }
            driving_s += ld;
            distance += i64::from(dd);
            drive += ld;
            max_drive = max_drive.max(drive);
            ld
        }};
    }

    let n = items.len();
    for (i, it) in items.iter().enumerate() {
        viols.clear();
        // 4. Thaw rule.
        let mut idle = 0;
        if let Some(tf) = ctx.frozen_at
            && i == ctx.plen
            && i > 0
            && t < tf
        {
            idle = tf - t;
            t = tf;
        }
        let act_trip = trip;
        let (arrival, wait, start, end, kind);
        match *it {
            It::Stop(j) => {
                let job = &p.jobs[j];
                let jl = job.location as usize;
                let ld = leg!(jl);
                arrival = t + ld;
                if drive > rules.max_continuous_driving && !reported {
                    viols.push(Violation::DrivingLimitExceeded {
                        over_s: drive - rules.max_continuous_driving,
                    });
                    drive_viols.push(i);
                    reported = true;
                }
                let w = (job.time_window.start - arrival).max(0);
                wait = w + idle;
                start = arrival + w;
                if start > job.time_window.end {
                    viols.push(Violation::LateArrival {
                        late_by_s: start - job.time_window.end,
                    });
                }
                end = start + job.service_duration;
                load = load.sub(job.delivery).add(job.pickup_empties);
                capacity_violations(load, v.capacity, &mut viols);
                missing_skills(job, v, &mut viols);
                service_s += job.service_duration;
                seq += 1;
                kind = full.then(|| ActivityKind::Stop {
                    job_id: job.id.clone(),
                    seq,
                });
                t = end;
                loc = jl;
            }
            It::Break => {
                arrival = t;
                wait = idle;
                start = t;
                end = t + rules.break_duration;
                drive = 0;
                reported = false;
                break_s += rules.break_duration;
                kind = full.then_some(ActivityKind::Break);
                t = end;
            }
            It::Reload => {
                let ld = if loc == d { 0 } else { leg!(d) };
                arrival = t + ld;
                if drive > rules.max_continuous_driving && !reported {
                    viols.push(Violation::DrivingLimitExceeded {
                        over_s: drive - rules.max_continuous_driving,
                    });
                    drive_viols.push(i);
                    reported = true;
                }
                wait = idle;
                start = arrival;
                end = if i + 1 == n {
                    start
                } else {
                    start + v.reload_duration
                };
                reload_s += end - start;
                trip += 1;
                load = trip_loads.get(trip).copied().unwrap_or(LoadVector::ZERO);
                capacity_violations(load, v.capacity, &mut viols);
                kind = full.then_some(ActivityKind::Reload);
                t = end;
                loc = d;
            }
        }
        waiting_s += wait;
        peak = peak.max(load);
        total_viol += u32::try_from(viols.len()).unwrap_or(u32::MAX);
        penalty += viols.iter().map(penalty_of).sum::<i64>();
        if let Some(kind) = kind {
            acts.push(Activity {
                kind,
                item_index: u32::try_from(i).unwrap_or(u32::MAX),
                trip: u8::try_from(act_trip).unwrap_or(u8::MAX),
                locked: i < ctx.plen,
                arrival,
                wait,
                start,
                end,
                load_after: load,
                drive_since_break_s: drive,
                violations: viols.clone(),
            });
        }
    }

    // 5. Return.
    let back;
    if ctx.disabled_at.is_some() {
        back = t;
    } else {
        if matches!(items.last(), Some(It::Reload)) {
            back = t;
        } else {
            let ld = leg!(d);
            back = t + ld;
            if drive > rules.max_continuous_driving && !reported {
                route_viols.push(Violation::DrivingLimitExceeded {
                    over_s: drive - rules.max_continuous_driving,
                });
                drive_viols.push(n);
            }
        }
        if back > v.shift.end {
            route_viols.push(Violation::ShiftOverrun {
                by_s: back - v.shift.end,
            });
        }
    }
    total_viol += u32::try_from(route_viols.len()).unwrap_or(u32::MAX);
    penalty += route_viols.iter().map(penalty_of).sum::<i64>();

    // 6. Totals.
    #[allow(clippy::cast_precision_loss)] // metres and seconds of one day fit f64 exactly
    let km = distance as f64 / 1000.0;
    let cost = v.fixed_cost + km * v.cost_per_km + f64::from(back - depart) / 3600.0 * v.cost_per_hour;
    let co2_kg = km * f64::from(v.co2_g_per_km) / 1000.0;
    let reload_count = items.iter().filter(|i| matches!(i, It::Reload)).count();
    let trips = reload_count + 1 - usize::from(matches!(items.last(), Some(It::Reload)));

    sum.cost = cost;
    sum.violations = total_viol;
    sum.penalty_s = penalty;
    sum.distance_m = distance;

    let route = full.then(|| EvaluatedRoute {
        vehicle_id: v.id.clone(),
        used: true,
        disabled_at: ctx.disabled_at,
        depart,
        back,
        trips: u8::try_from(trips).unwrap_or(u8::MAX),
        distance_m: i32::try_from(distance).unwrap_or(i32::MAX),
        driving_s,
        waiting_s,
        service_s,
        break_s,
        reload_s,
        max_drive_since_break_s: max_drive,
        cost,
        co2_kg,
        start_load: trip_loads[0],
        peak_load: peak,
        activities: acts,
        legs,
        violations: route_viols,
    });
    (sum, drive_viols, route)
}

/// Evaluate one route given its string items.
pub fn evaluate_route(
    p: &Problem,
    vehicle_id: &str,
    items: &[RouteItem],
    shift: &ShiftState,
) -> EvaluatedRoute {
    let lk = Lookup::new(p);
    evaluate_route_lk(p, &lk, vehicle_id, items, shift)
}

pub(crate) fn evaluate_route_lk(
    p: &Problem,
    lk: &Lookup,
    vehicle_id: &str,
    items: &[RouteItem],
    shift: &ShiftState,
) -> EvaluatedRoute {
    let vi = lk.vehicles.get(vehicle_id).copied().unwrap_or(0);
    let its = lk.to_its(items);
    let (_, _, r) = eval_core(p, lk, vi, &its, RouteCtx::of(shift, vehicle_id), true);
    r.unwrap_or_else(|| unreachable_route(vehicle_id))
}

fn unreachable_route(vehicle_id: &str) -> EvaluatedRoute {
    // `eval_core` with `full == true` always returns a route; this keeps the API total.
    EvaluatedRoute {
        vehicle_id: vehicle_id.to_owned(),
        used: false,
        disabled_at: None,
        depart: 0,
        back: 0,
        trips: 0,
        distance_m: 0,
        driving_s: 0,
        waiting_s: 0,
        service_s: 0,
        break_s: 0,
        reload_s: 0,
        max_drive_since_break_s: 0,
        cost: 0.0,
        co2_kg: 0.0,
        start_load: LoadVector::ZERO,
        peak_load: LoadVector::ZERO,
        activities: Vec::new(),
        legs: Vec::new(),
        violations: Vec::new(),
    }
}

/// Evaluate a whole plan. Routes appear in plan order.
pub fn evaluate(p: &Problem, plan: &Plan, shift: &ShiftState) -> EvaluatedPlan {
    let lk = Lookup::new(p);
    let routes: Vec<EvaluatedRoute> = plan
        .routes
        .iter()
        .map(|r| evaluate_route_lk(p, &lk, &r.vehicle_id, &r.items, shift))
        .collect();
    let kpis = kpis_of(p, &routes, plan.unassigned.len(), shift);
    EvaluatedPlan { routes, kpis }
}

/// 7. KPIs.
pub fn kpis_of(p: &Problem, routes: &[EvaluatedRoute], unassigned: usize, shift: &ShiftState) -> Kpis {
    let mut k = Kpis {
        vehicles_available: u32::try_from(
            p.vehicles
                .iter()
                .filter(|v| !shift.disabled.contains_key(&v.id))
                .count(),
        )
        .unwrap_or(0),
        unassigned_count: u32::try_from(unassigned).unwrap_or(u32::MAX),
        ..Kpis::default()
    };
    for r in routes.iter().filter(|r| r.used) {
        k.total_cost += r.cost;
        k.total_distance_m += r.distance_m;
        k.vehicles_used += 1;
        k.trip_count += u32::from(r.trips);
        k.total_wait_s += r.waiting_s;
        k.co2_kg += r.co2_kg;
        k.stops_assigned += u32::try_from(
            r.activities
                .iter()
                .filter(|a| matches!(a.kind, ActivityKind::Stop { .. }))
                .count(),
        )
        .unwrap_or(0);
    }
    k.violation_count =
        u32::try_from(routes.iter().map(EvaluatedRoute::violation_count).sum::<usize>()).unwrap_or(u32::MAX);
    k.cost_per_stop = if k.stops_assigned == 0 {
        0.0
    } else {
        k.total_cost / f64::from(k.stops_assigned)
    };
    k
}

/// `place_breaks` on index items (§5.2).
pub fn place_breaks_its(p: &Problem, lk: &Lookup, vi: usize, items: &[It], ctx: RouteCtx) -> Vec<It> {
    let plen = ctx.plen.min(items.len());
    // 1. Remove every Break at index ≥ P.len().
    let mut out: Vec<It> = items[..plen].to_vec();
    out.extend(items[plen..].iter().copied().filter(|i| *i != It::Break));
    let locked_breaks = out[..plen].iter().filter(|i| **i == It::Break).count();
    let budget = 2usize.saturating_sub(locked_breaks);
    // 2. Up to two times.
    for _ in 0..budget {
        let (_, dv, _) = eval_core(p, lk, vi, &out, ctx, false);
        let pos = dv.into_iter().map(|i| (i, i.max(plen))).find(|&(_, pos)| {
            // Skip positions right after a break: the counter is already reset there,
            // so a second break cannot help (single over-long leg or a locked violation).
            pos == 0 || out.get(pos - 1) != Some(&It::Break)
        });
        let Some((i, pos)) = pos else { break };
        if i == 0 {
            break;
        }
        out.insert(pos, It::Break);
    }
    out
}

/// `place_breaks(problem, vehicle, items, shift)` (§5.2).
pub fn place_breaks(
    p: &Problem,
    vehicle_id: &str,
    items: &[RouteItem],
    shift: &ShiftState,
) -> Vec<RouteItem> {
    let lk = Lookup::new(p);
    let Some(&vi) = lk.vehicles.get(vehicle_id) else {
        return items.to_vec();
    };
    let its = lk.to_its(items);
    to_route_items(
        p,
        &place_breaks_its(p, &lk, vi, &its, RouteCtx::of(shift, vehicle_id)),
    )
}
