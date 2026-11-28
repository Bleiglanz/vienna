//! `vrp-core` 1.25.0 adapter (S9, S14).
//!
//! vrp-core solves the task's scope as a single-trip problem without breaks; second trips
//! and breaks come from the engine-independent finisher (§5.4). A custom termination object
//! provides the millisecond deadline, cancel, progress ticks and incumbents; it reports to the
//! calling thread through a channel because vrp-core needs `'static` callbacks.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::ControlFlow;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rosomaxa::evolution::TelemetryMode;
use rosomaxa::prelude::{HeuristicContext, Termination};
use rosomaxa::utils::{Environment, Parallelism, Quota};
use vrp_core::construction::features::{
    CapacityFeatureBuilder, JobSkills, JobSkillsDimension, MinimizeUnassignedBuilder,
    TransportFeatureBuilder, VehicleSkillsDimension, create_skills_feature,
};
use vrp_core::construction::heuristics::InsertionContext;
use vrp_core::models::common::{
    Demand, Distance, Duration as CoreDuration, Location as CoreLocation, MultiDimLoad,
    Profile as CoreProfile, TimeWindow as CoreTimeWindow,
};
use vrp_core::models::problem::{
    Costs, Job as CoreJob, JobIdDimension, SimpleActivityCost, SingleBuilder, TransportCost, TravelTime,
    VehicleBuilder, VehicleDetailBuilder, VehicleIdDimension,
};
use vrp_core::models::solution::Route as CoreRoute;
use vrp_core::models::{GoalContext, GoalContextBuilder, ProblemBuilder, ViolationCode};
use vrp_core::solver::{RefinementContext, Solver, VrpConfigBuilder};
use vrp_domain::{
    LoadVector, Plan, ProgressTick, RouteItem, SolveError, SolveMode, SolveObserver, SolveOutcome, SolveTask,
    SolverCapabilities, VrpSolver, evaluate, evaluate_route,
};

#[derive(Debug, Clone, Copy)]
pub struct VrpCoreSolver {
    pub threads: usize,
    /// Advertise mid-shift support (residual problem mapping, S14).
    pub mid_shift: bool,
}

impl Default for VrpCoreSolver {
    fn default() -> Self {
        Self {
            threads: 2,
            mid_shift: true,
        }
    }
}

// ---------------------------------------------------------------- transport

struct MatrixTransport {
    n: usize,
    dur: [Vec<f64>; 2],
    dist: [Vec<f64>; 2],
}

impl MatrixTransport {
    fn new(p: &vrp_domain::Problem) -> Self {
        let n = p.locations.len();
        let flat = |m: &Vec<Vec<i32>>| {
            m.iter()
                .flat_map(|r| r.iter().map(|v| f64::from(*v)))
                .collect::<Vec<_>>()
        };
        Self {
            n,
            dur: [flat(&p.matrix.durations_s.truck), flat(&p.matrix.durations_s.van)],
            dist: [flat(&p.matrix.distances_m.truck), flat(&p.matrix.distances_m.van)],
        }
    }

    fn at(&self, m: &[Vec<f64>; 2], profile: usize, from: CoreLocation, to: CoreLocation) -> f64 {
        m[profile.min(1)].get(from * self.n + to).copied().unwrap_or(0.0)
    }
}

impl TransportCost for MatrixTransport {
    fn duration_approx(&self, profile: &CoreProfile, from: CoreLocation, to: CoreLocation) -> CoreDuration {
        self.at(&self.dur, profile.index, from, to)
    }
    fn distance_approx(&self, profile: &CoreProfile, from: CoreLocation, to: CoreLocation) -> Distance {
        self.at(&self.dist, profile.index, from, to)
    }
    fn duration(
        &self,
        route: &CoreRoute,
        from: CoreLocation,
        to: CoreLocation,
        _: TravelTime,
    ) -> CoreDuration {
        self.at(&self.dur, route.actor.vehicle.profile.index, from, to)
    }
    fn distance(&self, route: &CoreRoute, from: CoreLocation, to: CoreLocation, _: TravelTime) -> Distance {
        self.at(&self.dist, route.actor.vehicle.profile.index, from, to)
    }
}

// ---------------------------------------------------------------- residual scope

/// One free vehicle of the sub-problem.
#[derive(Debug, Clone)]
struct ScopeVehicle {
    idx: usize,
    prefix: Vec<RouteItem>,
    start_loc: usize,
    earliest: f64,
    capacity: LoadVector,
    fixed: f64,
    fresh: bool,
}

#[derive(Debug, Clone)]
struct Scope {
    vehicles: Vec<ScopeVehicle>,
    /// Job indices in the sub-problem.
    jobs: Vec<usize>,
    /// Extra skills per job index.
    job_skills: HashMap<usize, Vec<String>>,
}

fn load(v: LoadVector) -> MultiDimLoad {
    MultiDimLoad::new(vec![v.weight_kg, v.crates, v.pallets])
}

/// Free vehicles and jobs of the task, with the residual vehicle cases A/B/C of S14.3.
#[allow(clippy::too_many_lines)] // the three residual cases read best side by side
fn build_scope(task: &SolveTask) -> Scope {
    let p = &task.problem;
    let shift = &task.shift;
    let frozen = shift.frozen_at.map(f64::from);
    let free = task.free_vehicles();
    let job_idx: HashMap<&str, usize> = p
        .jobs
        .iter()
        .enumerate()
        .map(|(i, j)| (j.id.as_str(), i))
        .collect();
    let depot_loc = |vi: usize| {
        p.depots
            .iter()
            .find(|d| d.id == p.vehicles[vi].depot_id)
            .map_or(0, |d| d.location as usize)
    };
    let mut vehicles = Vec::new();
    let mut jobs = Vec::new();
    for &vi in &free {
        let v = &p.vehicles[vi];
        let route = task
            .current
            .route(&v.id)
            .map_or_else(Vec::new, |r| r.items.clone());
        let plen = shift.prefix_len(&v.id).min(route.len());
        let prefix = route[..plen].to_vec();
        for it in &route[plen..] {
            if let Some(j) = it.job_id().and_then(|j| job_idx.get(j)) {
                jobs.push(*j);
            }
        }
        let shift_start = f64::from(v.shift.start);
        let sv = if prefix.is_empty() {
            // A: not started
            let earliest = frozen.map_or(shift_start, |t| t.max(shift_start));
            let start_loc = depot_loc(vi);
            ScopeVehicle {
                idx: vi,
                prefix,
                start_loc,
                earliest,
                capacity: v.capacity,
                fixed: v.fixed_cost,
                fresh: true,
            }
        } else {
            let e = evaluate_route(p, &v.id, &prefix, shift);
            let last_end = e.activities.last().map_or(shift_start, |a| f64::from(a.end));
            let t0 = frozen.map_or(last_end, |t| t.max(last_end));
            if prefix.last() == Some(&RouteItem::Reload) {
                // C: back at the depot
                let start_loc = depot_loc(vi);
                ScopeVehicle {
                    idx: vi,
                    prefix,
                    start_loc,
                    earliest: t0,
                    capacity: v.capacity,
                    fixed: 0.0,
                    fresh: true,
                }
            } else {
                // B: on a trip — start where the last locked stop is, with what is on board
                let loc = prefix
                    .iter()
                    .rev()
                    .find_map(|i| {
                        i.job_id()
                            .and_then(|j| job_idx.get(j))
                            .map(|&j| p.jobs[j].location as usize)
                    })
                    .unwrap_or_else(|| depot_loc(vi));
                let after = e.activities.last().map_or(LoadVector::ZERO, |a| a.load_after);
                let onboard: LoadVector = shift
                    .onboard
                    .iter()
                    .filter(|(_, ov)| **ov == v.id)
                    .filter_map(|(j, _)| job_idx.get(j.as_str()))
                    .fold(LoadVector::ZERO, |acc, &j| acc.add(p.jobs[j].delivery));
                let occupied = after.sub(onboard).max(LoadVector::ZERO);
                let capacity = v.capacity.sub(occupied).max(LoadVector::ZERO);
                ScopeVehicle {
                    idx: vi,
                    prefix,
                    start_loc: loc,
                    earliest: t0,
                    capacity,
                    fixed: 0.0,
                    fresh: false,
                }
            }
        };
        vehicles.push(sv);
    }
    if !task.mode.is_resequence() {
        for j in &task.current.unassigned {
            if let Some(&ji) = job_idx.get(j.as_str()) {
                jobs.push(ji);
            }
        }
    }
    let frozen_on = shift.frozen_at.is_some();
    let mut job_skills: HashMap<usize, Vec<String>> = HashMap::new();
    for &ji in &jobs {
        let job = &p.jobs[ji];
        let mut extra = Vec::new();
        if let Some(v) = shift.onboard.get(&job.id) {
            extra.push(format!("__pin:{v}"));
        } else if frozen_on && !job.delivery.is_zero() {
            extra.push("__fresh".to_owned());
        }
        if let Some(v) = shift.pinned.get(&job.id) {
            extra.push(format!("__pin:{v}"));
        }
        job_skills.insert(ji, extra);
    }
    Scope {
        vehicles,
        jobs,
        job_skills,
    }
}

// ---------------------------------------------------------------- model building

type CoreProblem = vrp_core::models::Problem;

fn engine_err(x: impl std::fmt::Display) -> SolveError {
    SolveError::Engine(x.to_string())
}

fn build_problem(task: &SolveTask, scope: &Scope) -> Result<Arc<CoreProblem>, SolveError> {
    let p = &task.problem;
    let transport: Arc<dyn TransportCost> = Arc::new(MatrixTransport::new(p));
    let frozen_on = task.shift.frozen_at.is_some();
    let mut vehicles = Vec::new();
    for sv in &scope.vehicles {
        let v = &p.vehicles[sv.idx];
        let depot = p
            .depots
            .iter()
            .find(|d| d.id == v.depot_id)
            .map_or(0, |d| d.location as usize);
        let mut skills: HashSet<String> = v.skills.iter().cloned().collect();
        skills.insert(format!("__pin:{}", v.id));
        if sv.fresh || !frozen_on {
            skills.insert("__fresh".to_owned());
        }
        let detail = VehicleDetailBuilder::default()
            .set_start_location(sv.start_loc)
            .set_start_time(sv.earliest)
            .set_start_time_latest(f64::from(v.shift.end))
            .set_end_location(depot)
            .set_end_time(f64::from(v.shift.end))
            .build()
            .map_err(engine_err)?;
        let mut vehicle = VehicleBuilder::default()
            .id(&v.id)
            .set_profile_idx(usize::from(v.profile == vrp_domain::Profile::Van))
            .capacity(load(sv.capacity))
            .dimension(|d| {
                d.set_vehicle_skills(skills);
            })
            .add_detail(detail)
            .build()
            .map_err(engine_err)?;
        let per_s = v.cost_per_hour / 3600.0;
        vehicle.costs = Costs {
            fixed: sv.fixed,
            per_distance: v.cost_per_km / 1000.0,
            per_driving_time: per_s,
            per_waiting_time: per_s,
            per_service_time: per_s,
        };
        vehicles.push(vehicle);
    }
    let mut jobs: Vec<CoreJob> = Vec::new();
    for &ji in &scope.jobs {
        let j = &p.jobs[ji];
        let mut all: Vec<String> = j.required_skills.clone();
        all.extend(scope.job_skills.get(&ji).cloned().unwrap_or_default());
        let zero = MultiDimLoad::new(vec![0, 0, 0]);
        let job = SingleBuilder::default()
            .id(&j.id)
            .demand(Demand {
                pickup: (load(j.pickup_empties), zero),
                delivery: (load(j.delivery), zero),
            })
            .dimension(|d| {
                if !all.is_empty() {
                    d.set_job_skills(JobSkills::new(Some(all), None, None));
                }
            })
            .location(j.location as usize)
            .map_err(engine_err)?
            .duration(f64::from(j.service_duration))
            .map_err(engine_err)?
            .times(vec![CoreTimeWindow::new(
                f64::from(j.time_window.start),
                f64::from(j.time_window.end),
            )])
            .map_err(engine_err)?
            .build_as_job()
            .map_err(engine_err)?;
        jobs.push(job);
    }
    let goal = goal(transport.clone()).map_err(engine_err)?;
    let problem = ProblemBuilder::default()
        .add_jobs(jobs.into_iter())
        .add_vehicles(vehicles.into_iter())
        .with_goal(goal)
        .with_transport_cost(transport)
        .with_activity_cost(Arc::new(SimpleActivityCost::default()))
        .with_logger(Arc::new(|_: &str| {}))
        .build()
        .map_err(engine_err)?;
    Ok(Arc::new(problem))
}

fn goal(transport: Arc<dyn TransportCost>) -> vrp_core::prelude::GenericResult<GoalContext> {
    let unassigned = MinimizeUnassignedBuilder::new("min-unassigned").build()?;
    let cost = TransportFeatureBuilder::new("min-cost")
        .set_transport_cost(transport)
        .set_activity_cost(Arc::new(SimpleActivityCost::default()))
        .set_time_constrained(true)
        .build_minimize_cost()?;
    let capacity = CapacityFeatureBuilder::<MultiDimLoad>::new("capacity").build()?;
    let skills = create_skills_feature("skills", ViolationCode(10))?;
    GoalContextBuilder::with_features(&[unassigned, cost, capacity, skills])?.build()
}

// ---------------------------------------------------------------- results

/// `(vehicle id → job ids in order, unassigned job ids)`.
type Assignment = (BTreeMap<String, Vec<String>>, Vec<String>);

fn assignment_of_routes<'a>(
    routes: impl Iterator<Item = &'a CoreRoute>,
    unassigned: impl Iterator<Item = &'a CoreJob>,
) -> Assignment {
    let mut map = BTreeMap::new();
    for r in routes {
        let Some(vid) = r.actor.vehicle.dimens.get_vehicle_id() else {
            continue;
        };
        let jobs: Vec<String> = r
            .tour
            .jobs()
            .filter_map(|j| j.dimens().get_job_id().cloned())
            .collect();
        map.insert(vid.clone(), jobs);
    }
    let un = unassigned
        .filter_map(|j| j.dimens().get_job_id().cloned())
        .collect();
    (map, un)
}

fn assignment_of(ctx: &InsertionContext) -> Assignment {
    assignment_of_routes(
        ctx.solution
            .routes
            .iter()
            .map(vrp_core::construction::heuristics::RouteContext::route),
        ctx.solution.unassigned.keys().chain(ctx.solution.required.iter()),
    )
}

/// Full plan: free routes = prefix + solved stops; everything else from `current`.
fn merge(task: &SolveTask, scope: &Scope, a: &Assignment) -> Plan {
    let p = &task.problem;
    let mut plan = task.current.clone();
    let scope_jobs: HashSet<&str> = scope.jobs.iter().map(|&j| p.jobs[j].id.as_str()).collect();
    for sv in &scope.vehicles {
        let vid = &p.vehicles[sv.idx].id;
        let mut items = sv.prefix.clone();
        if let Some(stops) = a.0.get(vid) {
            items.extend(stops.iter().map(RouteItem::stop));
        }
        if let Some(r) = plan.route_mut(vid) {
            r.items = items;
        }
    }
    let assigned: HashSet<&str> = a.0.values().flatten().map(String::as_str).collect();
    plan.unassigned.retain(|j| !scope_jobs.contains(j.as_str()));
    for &j in &scope.jobs {
        let id = p.jobs[j].id.as_str();
        if !assigned.contains(id) {
            plan.unassigned.push(id.to_owned());
        }
    }
    plan
}

// ---------------------------------------------------------------- termination & quota

enum Msg {
    Progress {
        generation: u32,
        best: Option<Assignment>,
    },
    Incumbent(Assignment),
}

struct Deadline {
    deadline: Instant,
    cancel: Arc<AtomicBool>,
}

impl Quota for Deadline {
    fn is_reached(&self) -> bool {
        self.cancel.load(Ordering::Relaxed) || Instant::now() >= self.deadline
    }
}

type IncumbentSlot = (Option<Instant>, Option<Assignment>);

struct Reporter {
    deadline: Instant,
    /// Set on the first `is_termination` call, i.e. when the search itself starts. vrp-core
    /// builds initial solutions only while `estimate()` is below 5 %; measuring from before the
    /// model building (slow on small machines) left it with no initial solution at all.
    started: Mutex<Option<Instant>>,
    cancel: Arc<AtomicBool>,
    tx: Mutex<Sender<Msg>>,
    last_progress: Mutex<Option<Instant>>,
    last_incumbent: Mutex<IncumbentSlot>,
}

impl Termination for Reporter {
    type Context = RefinementContext;
    type Objective = GoalContext;

    fn is_termination(&self, ctx: &mut RefinementContext) -> bool {
        let now = Instant::now();
        if let Ok(mut s) = self.started.lock() {
            s.get_or_insert(now);
        }
        let progress_due = self.last_progress.lock().is_ok_and(|mut l| {
            let due = l.is_none_or(|t| now.duration_since(t) >= Duration::from_millis(150));
            if due {
                *l = Some(now);
            }
            due
        });
        if progress_due {
            let best = ctx.ranked().next().map(assignment_of);
            let generation = u32::try_from(ctx.statistics().generation).unwrap_or(u32::MAX);
            if let Ok(mut inc) = self.last_incumbent.lock() {
                let due = inc
                    .0
                    .is_none_or(|t| now.duration_since(t) >= Duration::from_millis(400));
                if due && best.is_some() && inc.1 != best {
                    inc.0 = Some(now);
                    inc.1.clone_from(&best);
                    if let (Some(b), Ok(tx)) = (best.clone(), self.tx.lock()) {
                        let _ = tx.send(Msg::Incumbent(b));
                    }
                }
            }
            if let Ok(tx) = self.tx.lock() {
                let _ = tx.send(Msg::Progress { generation, best });
            }
        }
        self.cancel.load(Ordering::Relaxed) || now >= self.deadline
    }

    fn estimate(&self, _: &RefinementContext) -> f64 {
        let Some(start) = self.started.lock().ok().and_then(|s| *s) else {
            return 0.0;
        };
        let total = self
            .deadline
            .saturating_duration_since(start)
            .as_secs_f64()
            .max(1e-3);
        (start.elapsed().as_secs_f64() / total).clamp(0.0, 1.0)
    }
}

impl VrpCoreSolver {
    fn relay(
        task: &SolveTask,
        scope: &Scope,
        observer: &dyn SolveObserver,
        cancel: &AtomicBool,
        t0: Instant,
        msg: Msg,
        last_generation: &mut u32,
    ) {
        match msg {
            Msg::Progress { generation, best } => {
                *last_generation = generation;
                let (cost, un, used) = best.as_ref().map_or((0.0, 0, 0), |b| {
                    let plan = merge(task, scope, b);
                    let k = evaluate(&task.problem, &plan, &task.shift).kpis;
                    (k.total_cost, k.unassigned_count, k.vehicles_used)
                });
                let tick = ProgressTick {
                    generation,
                    elapsed_ms: u32::try_from(t0.elapsed().as_millis()).unwrap_or(u32::MAX),
                    best_cost: cost,
                    unassigned_count: un,
                    vehicles_used: used,
                };
                if observer.on_progress(tick) == ControlFlow::Break(()) {
                    cancel.store(true, Ordering::Relaxed);
                }
            }
            Msg::Incumbent(a) => observer.on_incumbent(&merge(task, scope, &a)),
        }
    }
}

impl VrpSolver for VrpCoreSolver {
    fn name(&self) -> &'static str {
        "vrp-core"
    }

    fn capabilities(&self) -> SolverCapabilities {
        SolverCapabilities {
            global: true,
            regional: true,
            resequence: false,
            simultaneous_pickup_delivery: true,
            multi_dimensional_capacity: true,
            skills: true,
            pins: true,
            mid_shift: self.mid_shift,
            multi_trip: false,
            eu_breaks: false,
            incumbents: true,
        }
    }

    fn solve(&self, task: &SolveTask, observer: &dyn SolveObserver) -> Result<SolveOutcome, SolveError> {
        let missing = self.capabilities().missing_for(&task.mode, &task.shift);
        if !missing.is_empty() || matches!(task.mode, SolveMode::Resequence { .. }) {
            return Err(SolveError::Unsupported(missing));
        }
        task.current
            .validate(&task.problem)
            .map_err(|e| SolveError::InvalidInput(e.to_string()))?;
        let t0 = Instant::now();
        let scope = build_scope(task);
        if scope.jobs.is_empty() || scope.vehicles.is_empty() {
            return Ok(SolveOutcome {
                plan: task.current.clone(),
                generations: 0,
                elapsed_ms: 0,
            });
        }
        let problem = build_problem(task, &scope)?;
        let deadline = t0 + task.time_limit;
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx): (Sender<Msg>, Receiver<Msg>) = mpsc::channel();
        let env = Arc::new(Environment {
            parallelism: Parallelism::new_with_cpus(self.threads.max(1)),
            logger: Arc::new(|_: &str| {}),
            quota: Some(Arc::new(Deadline {
                deadline,
                cancel: cancel.clone(),
            })),
            ..Environment::default()
        });
        // Whole-second backstop; the reporter enforces the millisecond deadline.
        let backstop = usize::try_from(task.time_limit.as_secs()).unwrap_or(1) + 2;
        let mut config = VrpConfigBuilder::new(problem.clone())
            .set_environment(env)
            .set_telemetry_mode(TelemetryMode::None)
            .prebuild()
            .map_err(engine_err)?
            .with_max_time(Some(backstop))
            .with_max_generations(Some(1_000_000))
            .build()
            .map_err(engine_err)?;
        // NOTE: `with_termination` is ignored by `build()` in 1.25.0; replace the public field instead.
        config.termination = Box::new(Reporter {
            deadline,
            started: Mutex::new(None),
            cancel: cancel.clone(),
            tx: Mutex::new(tx),
            last_progress: Mutex::new(None),
            last_incumbent: Mutex::new((None, None)),
        });

        let mut last_generation = 0u32;
        let result = std::thread::scope(|s| {
            // Relay messages to the observer on a helper thread; vrp-core runs on this one.
            let (scope_ref, cancel_ref) = (&scope, &cancel);
            let relay = s.spawn(move || {
                let mut generation = 0u32;
                loop {
                    match rx.recv_timeout(Duration::from_millis(50)) {
                        Ok(msg) => {
                            Self::relay(task, scope_ref, observer, cancel_ref, t0, msg, &mut generation);
                        }
                        Err(mpsc::RecvTimeoutError::Timeout) => {
                            if observer.cancelled() {
                                cancel_ref.store(true, Ordering::Relaxed);
                            }
                        }
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    }
                }
                generation
            });
            let solved = Solver::new(problem, config).solve().map_err(|e| e.to_string());
            last_generation = relay.join().unwrap_or(0);
            solved
        });
        let a = match result {
            Ok(solution) => {
                assignment_of_routes(solution.routes.iter(), solution.unassigned.iter().map(|(j, _)| j))
            }
            // No individual within the time limit (very slow machine): hand the whole scope to
            // the finisher, whose insertion and local search then build the plan.
            Err(e) if e.contains("cannot find any solution") => (BTreeMap::new(), Vec::new()),
            Err(e) => return Err(SolveError::Engine(e)),
        };
        Ok(SolveOutcome {
            plan: merge(task, &scope, &a),
            generations: last_generation,
            elapsed_ms: u32::try_from(t0.elapsed().as_millis()).unwrap_or(u32::MAX),
        })
    }
}
