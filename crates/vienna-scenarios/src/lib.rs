//! The three demo scenarios (Appendix A), the naive baseline generator (S4.4) and
//! rush-order injection (§5.5 *Inject*).

pub mod data;

use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use thiserror::Error;
use ts_rs::TS;
use vienna_routing::{Districts, Router, RoutingError, extend_matrix, in_bbox};
use vrp_domain::rng::SplitMix64;
use vrp_domain::{
    Depot, DrivingRules, GeoPoint, Job, JobKind, JobOrigin, LoadVector, LocalSearchSolver, Location,
    NullObserver, PerProfile, Plan, Problem, Profile, RouteItem, RoutePlan, Seconds, ShiftState, SolveMode,
    SolveTask, SolverCapabilities, TimeWindow, VrpSolver, evaluate, finish, freeze, place_breaks,
};

use crate::data::{
    CUSTOMERS, DEMAND_SEED, DEPOTS, FLEET, INNER, INNER_CRUNCH, RUSH_PRESETS, Template, template,
};

pub const MORNING_WAVE: &str = "vienna-morning-wave";
pub const INNERE_STADT: &str = "innere-stadt-crunch";
pub const MID_SHIFT: &str = "mid-shift-disruption";

/// Freeze time of scenario 3: 09:15.
pub const DISRUPTION_AT: Seconds = 33_300;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct LocalizedText {
    pub en: String,
    pub de: String,
}

impl LocalizedText {
    pub fn new(en: &str, de: &str) -> Self {
        Self {
            en: en.to_owned(),
            de: de.to_owned(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ScenarioInfo {
    pub id: String,
    pub title: LocalizedText,
    pub description: LocalizedText,
    pub job_count: u32,
    pub vehicle_count: u32,
}

#[derive(Clone, Debug)]
pub struct Scenario {
    pub info: ScenarioInfo,
    pub problem: Problem,
    pub baseline: Plan,
    pub shift: ShiftState,
    pub initial_clock: Seconds,
}

#[derive(Debug, Error)]
pub enum ScenarioError {
    #[error("{id} snaps {offset_m:.0} m away from the {profile:?} network")]
    SnapTooFar {
        id: String,
        profile: Profile,
        offset_m: f64,
    },
    #[error("routing: {0}")]
    Routing(#[from] RoutingError),
    #[error("{0}")]
    Domain(#[from] vrp_domain::DomainError),
    #[error("solver: {0}")]
    Solve(#[from] vrp_domain::SolveError),
    #[error("inject: {0}")]
    Inject(#[from] InjectError),
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum InjectError {
    #[error("unknown preset {0}")]
    UnknownPreset(String),
    #[error("the point is not reachable by road")]
    NotRoutable,
    #[error("routing: {0}")]
    Routing(#[from] RoutingError),
}

fn snap(router: &dyn Router, id: &str, p: GeoPoint, max_offset: f64) -> Result<Location, ScenarioError> {
    let mut sp = Vec::with_capacity(2);
    for profile in Profile::ALL {
        let s = router.snap(p, profile)?;
        if s.offset_m > max_offset {
            return Err(ScenarioError::SnapTooFar {
                id: id.to_owned(),
                profile,
                offset_m: s.offset_m,
            });
        }
        sp.push(s);
    }
    Ok(Location {
        requested: p,
        snapped: PerProfile {
            truck: sp[0],
            van: sp[1],
        },
    })
}

struct JobSpec<'a> {
    id: &'a str,
    name: &'a str,
    kind: JobKind,
    district: u8,
    point: GeoPoint,
    tpl: Template,
}

/// Demands from the kind templates with `SplitMix64(seed)` in job-id order: crates, then pallets.
#[allow(clippy::cast_possible_truncation)] // empties counts are small and rounded down on purpose
fn demands(specs: &[JobSpec<'_>]) -> Vec<(LoadVector, LoadVector)> {
    let mut order: Vec<usize> = (0..specs.len()).collect();
    order.sort_by_key(|&i| specs[i].id);
    let mut rng = SplitMix64::new(DEMAND_SEED);
    let mut out = vec![(LoadVector::ZERO, LoadVector::ZERO); specs.len()];
    for i in order {
        let t = specs[i].tpl;
        let crates = rng.range_i32(t.crates.0, t.crates.1);
        let pallets = rng.range_i32(t.pallets.0, t.pallets.1);
        let ec = (f64::from(crates) * t.empties.0).floor() as i32;
        let ep = (f64::from(pallets) * t.empties.1).floor() as i32;
        out[i] = (
            LoadVector::new(crates * 14 + pallets * 350, crates, pallets),
            LoadVector::new(ec * 3 + ep * 25, ec, ep),
        );
    }
    out
}

fn build_problem(
    router: &dyn Router,
    scenario_id: &str,
    fleet: &[&str],
    specs: &[JobSpec<'_>],
) -> Result<Problem, ScenarioError> {
    let mut locations = Vec::new();
    let mut depots = Vec::new();
    for d in &DEPOTS {
        let loc = snap(
            router,
            d.id,
            GeoPoint {
                lat: d.lat,
                lon: d.lon,
            },
            400.0,
        )?;
        depots.push(Depot {
            id: d.id.to_owned(),
            name: d.name.to_owned(),
            location: u32::try_from(locations.len()).unwrap_or(0),
        });
        locations.push(loc);
    }
    let dem = demands(specs);
    let mut jobs = Vec::new();
    for (s, (delivery, empties)) in specs.iter().zip(dem) {
        let loc = snap(router, s.id, s.point, 400.0)?;
        jobs.push(Job {
            id: s.id.to_owned(),
            customer_name: s.name.to_owned(),
            kind: s.kind,
            origin: JobOrigin::Scheduled,
            district: s.district,
            location: u32::try_from(locations.len()).unwrap_or(0),
            time_window: TimeWindow {
                start: s.tpl.window.0,
                end: s.tpl.window.1,
            },
            service_duration: s.tpl.service_min * 60,
            delivery,
            pickup_empties: empties,
            required_skills: s.tpl.skill.map_or_else(Vec::new, |k| vec![k.to_owned()]),
        });
        locations.push(loc);
    }
    let matrix = router.matrix(&locations)?;
    let vehicles = FLEET
        .iter()
        .filter(|v| fleet.contains(&v.id))
        .map(data::VehicleRow::to_vehicle)
        .collect();
    Ok(Problem {
        scenario_id: scenario_id.to_owned(),
        graph_version: router.graph_version().to_owned(),
        rules: DrivingRules::default(),
        locations,
        depots,
        matrix,
        vehicles,
        jobs,
    })
}

fn customer_spec(id: &str) -> Option<JobSpec<'static>> {
    CUSTOMERS.iter().find(|c| c.id == id).map(|c| JobSpec {
        id: c.id,
        name: c.name,
        kind: c.kind,
        district: c.district,
        point: GeoPoint {
            lat: c.lat,
            lon: c.lon,
        },
        tpl: template(c.kind, c.chilled),
    })
}

pub fn morning_wave_problem(router: &dyn Router) -> Result<Problem, ScenarioError> {
    let specs: Vec<JobSpec<'_>> = CUSTOMERS.iter().filter_map(|c| customer_spec(c.id)).collect();
    build_problem(
        router,
        MORNING_WAVE,
        &["T1", "T2", "T3", "V1", "V2", "V3"],
        &specs,
    )
}

pub fn innere_stadt_problem(router: &dyn Router) -> Result<Problem, ScenarioError> {
    let mut specs: Vec<JobSpec<'_>> = ["C07", "C08", "C10", "C11", "C13", "C14", "C15", "C16"]
        .iter()
        .filter_map(|id| customer_spec(id))
        .collect();
    specs.extend(INNER.iter().map(|&(id, name, lat, lon)| JobSpec {
        id,
        name,
        kind: JobKind::InnerGastro,
        district: 1,
        point: GeoPoint { lat, lon },
        tpl: INNER_CRUNCH,
    }));
    build_problem(router, INNERE_STADT, &["V1", "V2", "V3", "T1"], &specs)
}

/// Total plan violations.
fn violations(p: &Problem, plan: &Plan) -> u32 {
    evaluate(p, plan, &ShiftState::default()).kpis.violation_count
}

fn cost(p: &Problem, plan: &Plan) -> f64 {
    evaluate(p, plan, &ShiftState::default()).kpis.total_cost
}

fn rebreak(p: &Problem, plan: &mut Plan, vehicle_id: &str) {
    if let Some(r) = plan.route_mut(vehicle_id) {
        r.items = place_breaks(p, vehicle_id, &r.items, &ShiftState::default());
    }
}

fn stops_of(r: &RoutePlan) -> Vec<String> {
    r.items
        .iter()
        .filter_map(|i| i.job_id().map(str::to_owned))
        .collect()
}

/// The "naive dispatcher" baseline (S4.4). Deterministic, deliberately not optimised.
pub fn naive_baseline(p: &Problem) -> Plan {
    naive_baseline_with(p, false)
}

/// Splits each tour (in its time order) into trips whenever the next stop would overload the
/// vehicle: the dispatcher sends the van back to reload (scenario 2, Appendix A.2).
fn split_overloaded(p: &Problem, plan: &mut Plan) {
    for (r, v) in plan.routes.iter_mut().zip(&p.vehicles) {
        let fits = |l: LoadVector| {
            l.weight_kg <= v.capacity.weight_kg
                && l.crates <= v.capacity.crates
                && l.pallets <= v.capacity.pallets
        };
        let jobs: Vec<&Job> = r
            .items
            .iter()
            .filter_map(|i| i.job_id())
            .filter_map(|id| p.jobs.iter().find(|j| j.id == id))
            .collect();
        let mut trips: Vec<Vec<&Job>> = vec![Vec::new()];
        for j in jobs {
            let mut cand = trips.last().cloned().unwrap_or_default();
            cand.push(j);
            let start = cand.iter().fold(LoadVector::ZERO, |a, x| a.add(x.delivery));
            let mut load = start;
            let mut ok = fits(start);
            for x in &cand {
                load = load.sub(x.delivery).add(x.pickup_empties);
                ok &= fits(load);
            }
            let can_split =
                trips.len() < usize::from(v.max_trips) && trips.last().is_some_and(|t| !t.is_empty());
            if ok || !can_split {
                if let Some(t) = trips.last_mut() {
                    t.push(j);
                }
            } else {
                trips.push(vec![j]);
            }
        }
        let mut items = Vec::new();
        for (k, t) in trips.iter().enumerate() {
            if k > 0 {
                items.push(RouteItem::Reload);
            }
            items.extend(t.iter().map(|j| RouteItem::stop(&j.id)));
        }
        r.items = items;
    }
}

fn naive_baseline_with(p: &Problem, reload_when_full: bool) -> Plan {
    let mut jobs: Vec<&Job> = p.jobs.iter().collect();
    jobs.sort_by(|a, b| (a.time_window.start, &a.id).cmp(&(b.time_window.start, &b.id)));
    let n = p.vehicles.len();
    let mut tours: Vec<Vec<&Job>> = vec![Vec::new(); n];
    let mut unassigned = Vec::new();
    let mut cursor = 0;
    let mut loads = vec![LoadVector::ZERO; n];
    for j in jobs {
        let skill_ok = |v: usize| j.required_skills.iter().all(|s| p.vehicles[v].skills.contains(s));
        let fits = |v: usize, loads: &[LoadVector]| {
            let l = loads[v].add(j.delivery);
            let c = p.vehicles[v].capacity;
            l.weight_kg <= c.weight_kg && l.crates <= c.crates && l.pallets <= c.pallets
        };
        // A dispatcher does not knowingly overload a vehicle; if nothing fits, skills decide.
        let pick = (0..n)
            .map(|k| (cursor + k) % n)
            .find(|&v| skill_ok(v) && fits(v, &loads))
            .or_else(|| (0..n).map(|k| (cursor + k) % n).find(|&v| skill_ok(v)));
        if let Some(v) = pick {
            tours[v].push(j);
            loads[v] = loads[v].add(j.delivery);
            cursor = v + 1;
        } else {
            unassigned.push(j.id.clone());
        }
    }
    let mut plan = Plan {
        routes: p
            .vehicles
            .iter()
            .zip(tours)
            .map(|(v, mut t)| {
                t.sort_by(|a, b| (a.time_window.start, &a.id).cmp(&(b.time_window.start, &b.id)));
                RoutePlan {
                    vehicle_id: v.id.clone(),
                    items: t.iter().map(|j| RouteItem::stop(&j.id)).collect(),
                }
            })
            .collect(),
        unassigned,
    };
    if reload_when_full {
        split_overloaded(p, &mut plan);
    }
    let ids: Vec<String> = p.vehicles.iter().map(|v| v.id.clone()).collect();
    for id in &ids {
        rebreak(p, &mut plan, id);
    }
    repair(p, &mut plan, &ids);
    // Keep at least two visible breaches.
    let mut moved: Vec<String> = Vec::new();
    while violations(p, &plan) < 2 {
        let candidate = plan
            .routes
            .iter()
            .flat_map(|r| stops_of(r).into_iter().map(move |j| (r.vehicle_id.clone(), j)))
            .filter(|(_, j)| !moved.contains(j))
            .min_by_key(|(_, j)| {
                let job = p.jobs.iter().find(|x| &x.id == j);
                (job.map_or(i32::MAX, |x| x.time_window.end), j.clone())
            });
        let Some((v, j)) = candidate else { break };
        moved.push(j.clone());
        if let Some(r) = plan.route_mut(&v) {
            r.items.retain(|i| i.job_id() != Some(j.as_str()));
            r.items.push(RouteItem::stop(&j));
        }
        rebreak(p, &mut plan, &v);
    }
    plan
}

/// Repair only while there are more than three violations: move a stop of a violating
/// route — the first violating stop first — to the position with the largest violation
/// reduction (ties: smallest cost increase).
fn repair(p: &Problem, plan: &mut Plan, ids: &[String]) {
    let mut guard = 0;
    while violations(p, plan) > 3 && guard < 100 {
        guard += 1;
        let base_v = violations(p, plan);
        let base_c = cost(p, plan);
        let mut best: Option<(u32, f64, Plan)> = None;
        for (v, job) in repair_candidates(p, plan) {
            let mut without = plan.clone();
            if let Some(r) = without.route_mut(&v) {
                r.items.retain(|i| i.job_id() != Some(job.as_str()));
            }
            for target in ids {
                let len = without.route(target).map_or(0, |r| r.items.len());
                for pos in 0..=len {
                    let mut cand = without.clone();
                    if let Some(r) = cand.route_mut(target) {
                        r.items.insert(pos, RouteItem::stop(&job));
                    }
                    rebreak(p, &mut cand, &v);
                    rebreak(p, &mut cand, target);
                    if cand.validate(p).is_err() {
                        continue;
                    }
                    let cv = violations(p, &cand);
                    if cv >= base_v {
                        continue;
                    }
                    let cc = cost(p, &cand) - base_c;
                    if best
                        .as_ref()
                        .is_none_or(|(bv, bc, _)| cv < *bv || (cv == *bv && cc < *bc))
                    {
                        best = Some((cv, cc, cand));
                    }
                }
            }
            if best.is_some() {
                break; // the earliest candidate that helps wins
            }
        }
        match best {
            Some((_, _, cand)) => *plan = cand,
            None => break,
        }
    }
}

/// The first violating stop, then every other stop of a route that has violations.
fn repair_candidates(p: &Problem, plan: &Plan) -> Vec<(String, String)> {
    let e = evaluate(p, plan, &ShiftState::default());
    let mut out: Vec<(String, String)> = first_violating_stop(p, plan).into_iter().collect();
    for r in e.routes.iter().filter(|r| r.violation_count() > 0) {
        for a in &r.activities {
            if let vrp_domain::ActivityKind::Stop { job_id, .. } = &a.kind {
                let c = (r.vehicle_id.clone(), job_id.clone());
                if !out.contains(&c) {
                    out.push(c);
                }
            }
        }
    }
    out
}

fn first_violating_stop(p: &Problem, plan: &Plan) -> Option<(String, String)> {
    let e = evaluate(p, plan, &ShiftState::default());
    e.routes.iter().find_map(|r| {
        r.activities.iter().find_map(|a| match &a.kind {
            vrp_domain::ActivityKind::Stop { job_id, .. } if !a.violations.is_empty() => {
                Some((r.vehicle_id.clone(), job_id.clone()))
            }
            _ => None,
        })
    })
}

fn info(id: &str, title: LocalizedText, description: LocalizedText, p: &Problem) -> ScenarioInfo {
    ScenarioInfo {
        id: id.to_owned(),
        title,
        description,
        job_count: u32::try_from(p.jobs.len()).unwrap_or(0),
        vehicle_count: u32::try_from(p.vehicles.len()).unwrap_or(0),
    }
}

pub fn morning_wave(router: &dyn Router) -> Result<Scenario, ScenarioError> {
    let problem = morning_wave_problem(router)?;
    let baseline = naive_baseline(&problem);
    Ok(Scenario {
        info: info(
            MORNING_WAVE,
            LocalizedText::new("Morning wave", "Morgenwelle"),
            LocalizedText::new(
                "Gastronomy, hotels and retail across all districts; a manual plan with room for improvement.",
                "Gastronomie, Hotels und Handel in allen Bezirken; ein manueller Plan mit Luft nach oben.",
            ),
            &problem,
        ),
        initial_clock: data::SHIFT.start,
        problem,
        baseline,
        shift: ShiftState::default(),
    })
}

pub fn innere_stadt(router: &dyn Router) -> Result<Scenario, ScenarioError> {
    let problem = innere_stadt_problem(router)?;
    let baseline = naive_baseline_with(&problem, true);
    Ok(Scenario {
        info: info(
            INNERE_STADT,
            LocalizedText::new("Innere Stadt", "Innere Stadt"),
            LocalizedText::new(
                "District 1: deliveries must start by 09:30, and every stop returns more empties than it receives.",
                "1. Bezirk: Zustellung bis 09:30, und jeder Stopp gibt mehr Leergut zurück, als er erhält.",
            ),
            &problem,
        ),
        initial_clock: data::SHIFT.start,
        problem,
        baseline,
        shift: ShiftState::default(),
    })
}

/// Scenario 3, built deterministically from scenario 1 (Appendix A.3).
pub fn mid_shift(router: &dyn Router, districts: &Districts) -> Result<Scenario, ScenarioError> {
    let mut problem = morning_wave_problem(router)?;
    MID_SHIFT.clone_into(&mut problem.scenario_id);
    let start = naive_baseline(&problem);
    let task = SolveTask {
        problem: Arc::new(problem.clone()),
        current: start,
        shift: ShiftState::default(),
        mode: SolveMode::Global,
        time_limit: Duration::from_secs(10),
        seed: Some(7),
        max_iterations: Some(6000),
    };
    let solved = LocalSearchSolver.solve(&task, &NullObserver)?;
    let plan = finish(&task, &solved.plan, &SolverCapabilities::ALL, None);
    // The used truck with the most unlocked stops at 09:15; ties by id.
    let (_, probe) = freeze(&problem, &plan, &ShiftState::default(), DISRUPTION_AT, None)?;
    let e = evaluate(&problem, &plan, &ShiftState::default());
    let breakdown = problem
        .vehicles
        .iter()
        .zip(&e.routes)
        .filter(|(v, r)| v.profile == Profile::Truck && r.used)
        .map(|(v, _)| {
            let route = plan.route(&v.id).map_or(0, |r| stops_of(r).len());
            let locked = probe
                .locked
                .get(&v.id)
                .map_or(0, |pre| pre.iter().filter(|i| i.job_id().is_some()).count());
            (route.saturating_sub(locked), v.id.clone())
        })
        .max_by(|a, b| a.0.cmp(&b.0).then_with(|| b.1.cmp(&a.1)))
        .map(|(_, id)| id);
    let (mut plan, shift) = freeze(
        &problem,
        &plan,
        &ShiftState::default(),
        DISRUPTION_AT,
        breakdown.as_deref(),
    )?;
    let orders = [
        ("cafe_empties", 48.2033, 16.3585),
        ("keg_return", 48.2290, 16.4120),
        ("pallet_return", 48.1920, 16.4150),
    ];
    for (n, (preset, lat, lon)) in orders.into_iter().enumerate() {
        let (next, job_id) = inject_rush(
            &problem,
            router,
            districts,
            preset,
            GeoPoint { lat, lon },
            DISRUPTION_AT,
            n + 1,
        )?;
        problem = next;
        plan.unassigned.push(job_id);
    }
    Ok(Scenario {
        info: info(
            MID_SHIFT,
            LocalizedText::new("Mid-shift disruption", "Störung im laufenden Betrieb"),
            LocalizedText::new(
                "09:15 — a truck has broken down and three pickup orders have just come in.",
                "09:15 – ein Lkw ist ausgefallen, drei Abholaufträge sind soeben eingegangen.",
            ),
            &problem,
        ),
        problem,
        baseline: plan,
        shift,
        initial_clock: DISRUPTION_AT,
    })
}

pub fn build_all(router: &dyn Router, districts: &Districts) -> Result<Vec<Scenario>, ScenarioError> {
    Ok(vec![
        morning_wave(router)?,
        innere_stadt(router)?,
        mid_shift(router, districts)?,
    ])
}

pub fn rush_preset(id: &str) -> Option<&'static data::RushPreset> {
    RUSH_PRESETS.iter().find(|p| p.id == id)
}

/// Adds rush order number `n` (`R<nn>`) at `point` to a copy of `p` (§5.5 *Inject*).
/// Returns the new problem and the job id; the caller appends it to `unassigned`.
pub fn inject_rush(
    p: &Problem,
    router: &dyn Router,
    districts: &Districts,
    preset_id: &str,
    point: GeoPoint,
    at: Seconds,
    n: usize,
) -> Result<(Problem, String), InjectError> {
    let preset = rush_preset(preset_id).ok_or_else(|| InjectError::UnknownPreset(preset_id.to_owned()))?;
    if !in_bbox(router.bbox(), point) {
        return Err(InjectError::NotRoutable);
    }
    let mut snapped = Vec::with_capacity(2);
    for profile in Profile::ALL {
        let s = router
            .snap(point, profile)
            .map_err(|_| InjectError::NotRoutable)?;
        if s.offset_m > 300.0 {
            return Err(InjectError::NotRoutable);
        }
        snapped.push(s);
    }
    let mut next = p.clone();
    next.locations.push(Location {
        requested: point,
        snapped: PerProfile {
            truck: snapped[0],
            van: snapped[1],
        },
    });
    extend_matrix(router, &next.locations, &mut next.matrix)?;
    let latest_end = p
        .vehicles
        .iter()
        .map(|v| v.shift.end)
        .max()
        .unwrap_or(at + 3 * 3600);
    let id = format!("R{n:02}");
    next.jobs.push(Job {
        id: id.clone(),
        customer_name: format!("{} #{n}", preset.title_en),
        kind: JobKind::Rush,
        origin: JobOrigin::Rush {
            injected_at: at,
            preset: preset.id.to_owned(),
        },
        district: districts.district_of(point),
        location: u32::try_from(next.locations.len() - 1).unwrap_or(0),
        time_window: TimeWindow {
            start: at,
            end: (at + 3 * 3600).min(latest_end - 1800),
        },
        service_duration: preset.service_s,
        delivery: LoadVector::ZERO,
        pickup_empties: preset.pickup,
        required_skills: preset.skill.map_or_else(Vec::new, |s| vec![s.to_owned()]),
    });
    Ok((next, id))
}
