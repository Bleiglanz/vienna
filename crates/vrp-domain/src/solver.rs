//! Solver interface (§5.4).

use std::collections::{BTreeSet, HashMap};
use std::ops::ControlFlow;
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use thiserror::Error;
use ts_rs::TS;

use crate::shift::ShiftState;
use crate::types::{Cost, Plan, Problem, RouteItem};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export)]
pub enum SolveMode {
    /// All enabled vehicles, all unlocked jobs, all unassigned.
    Global,
    /// Only these vehicles, their unlocked jobs, all unassigned.
    Regional { vehicle_ids: Vec<String> },
    /// Order within each trip only; `None` = all vehicles.
    Resequence { vehicle_ids: Option<Vec<String>> },
}

impl SolveMode {
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Global => "global",
            Self::Regional { .. } => "regional",
            Self::Resequence { .. } => "resequence",
        }
    }

    pub const fn is_resequence(&self) -> bool {
        matches!(self, Self::Resequence { .. })
    }
}

#[allow(clippy::struct_excessive_bools)] // a capability manifest is a set of flags by design
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SolverCapabilities {
    pub global: bool,
    pub regional: bool,
    pub resequence: bool,
    pub simultaneous_pickup_delivery: bool,
    pub multi_dimensional_capacity: bool,
    pub skills: bool,
    /// Keeps pinned jobs on their vehicle.
    pub pins: bool,
    /// Honours locked prefixes, onboard goods, disabled vehicles.
    pub mid_shift: bool,
    /// Creates Reload items itself.
    pub multi_trip: bool,
    /// Places breaks itself.
    pub eu_breaks: bool,
    /// Reports intermediate plans.
    pub incumbents: bool,
}

impl SolverCapabilities {
    pub const ALL: Self = Self {
        global: true,
        regional: true,
        resequence: true,
        simultaneous_pickup_delivery: true,
        multi_dimensional_capacity: true,
        skills: true,
        pins: true,
        mid_shift: true,
        multi_trip: true,
        eu_breaks: true,
        incumbents: true,
    };

    /// Hard requirements of `task` that these capabilities lack.
    pub fn missing_for(&self, mode: &SolveMode, shift: &ShiftState) -> Vec<String> {
        let mut missing = Vec::new();
        let mode_ok = match mode {
            SolveMode::Global => self.global,
            SolveMode::Regional { .. } => self.regional,
            SolveMode::Resequence { .. } => self.resequence,
        };
        if !mode_ok {
            missing.push(mode.name().to_owned());
        }
        if shift.frozen_at.is_some() && !self.mid_shift {
            missing.push("mid_shift".to_owned());
        }
        if !shift.pinned.is_empty() && !self.pins {
            missing.push("pins".to_owned());
        }
        missing
    }
}

#[derive(Clone, Debug)]
pub struct SolveTask {
    pub problem: Arc<Problem>,
    pub current: Plan,
    pub shift: ShiftState,
    pub mode: SolveMode,
    pub time_limit: Duration,
    /// Both set → deterministic, time limit ignored.
    pub seed: Option<u64>,
    pub max_iterations: Option<u64>,
}

impl SolveTask {
    pub const fn deterministic(&self) -> bool {
        self.seed.is_some() && self.max_iterations.is_some()
    }

    /// Free vehicles `F`: the mode's vehicles minus disabled ones, in problem order.
    pub fn free_vehicles(&self) -> Vec<usize> {
        let wanted: Option<BTreeSet<&str>> = match &self.mode {
            SolveMode::Global | SolveMode::Resequence { vehicle_ids: None } => None,
            SolveMode::Regional { vehicle_ids }
            | SolveMode::Resequence {
                vehicle_ids: Some(vehicle_ids),
            } => Some(vehicle_ids.iter().map(String::as_str).collect()),
        };
        self.problem
            .vehicles
            .iter()
            .enumerate()
            .filter(|(_, v)| wanted.as_ref().is_none_or(|w| w.contains(v.id.as_str())))
            .filter(|(_, v)| !self.shift.disabled.contains_key(&v.id))
            .map(|(i, _)| i)
            .collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ProgressTick {
    pub generation: u32,
    pub elapsed_ms: u32,
    pub best_cost: Cost,
    pub unassigned_count: u32,
    pub vehicles_used: u32,
}

#[derive(Clone, Debug)]
pub struct SolveOutcome {
    pub plan: Plan,
    pub generations: u32,
    pub elapsed_ms: u32,
}

pub trait SolveObserver: Send + Sync {
    /// `Break` = cancel.
    fn on_progress(&self, tick: ProgressTick) -> ControlFlow<()>;
    /// A new best complete plan.
    fn on_incumbent(&self, plan: &Plan);
    /// Has the run been cancelled? Lets the finisher stop early. Default: never.
    fn cancelled(&self) -> bool {
        false
    }
}

/// An observer that ignores everything (tests, scenario building).
#[derive(Debug, Default, Clone, Copy)]
pub struct NullObserver;

impl SolveObserver for NullObserver {
    fn on_progress(&self, _tick: ProgressTick) -> ControlFlow<()> {
        ControlFlow::Continue(())
    }
    fn on_incumbent(&self, _plan: &Plan) {}
}

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum SolveError {
    #[error("unsupported: {}", .0.join(", "))]
    Unsupported(Vec<String>),
    #[error("invalid input: {0}")]
    InvalidInput(String),
    #[error("engine error: {0}")]
    Engine(String),
}

pub trait VrpSolver: Send + Sync + std::fmt::Debug {
    /// "local-search" | "vrp-core"
    fn name(&self) -> &'static str;
    fn capabilities(&self) -> SolverCapabilities;
    /// Blocking. Returns within `time_limit + 500 ms`. The returned plan covers all vehicles and jobs.
    fn solve(&self, task: &SolveTask, observer: &dyn SolveObserver) -> Result<SolveOutcome, SolveError>;
}

#[derive(Clone, Debug, PartialEq, Eq, Error)]
#[error("scope violated: {0}")]
pub struct ScopeError(pub String);

/// Trip index of every job on a route (trips split at reloads).
fn trips_of(items: &[RouteItem]) -> HashMap<&str, usize> {
    let mut t = 0;
    let mut out = HashMap::new();
    for it in items {
        match it {
            RouteItem::Reload => t += 1,
            RouteItem::Stop { job_id } => {
                out.insert(job_id.as_str(), t);
            }
            RouteItem::Break => {}
        }
    }
    out
}

/// Everything outside the task's scope is identical; Resequence keeps vehicle and trip.
pub fn check_scope(before: &Plan, after: &Plan, task: &SolveTask) -> Result<(), ScopeError> {
    let free: BTreeSet<&str> = task
        .free_vehicles()
        .into_iter()
        .map(|i| task.problem.vehicles[i].id.as_str())
        .collect();
    if before.routes.len() != after.routes.len() {
        return Err(ScopeError("route count changed".into()));
    }
    for (b, a) in before.routes.iter().zip(&after.routes) {
        if b.vehicle_id != a.vehicle_id {
            return Err(ScopeError("route order changed".into()));
        }
        if !free.contains(b.vehicle_id.as_str()) {
            if b.items != a.items {
                return Err(ScopeError(format!(
                    "{} is outside the scope but changed",
                    b.vehicle_id
                )));
            }
            continue;
        }
        let plen = task.shift.prefix_len(&b.vehicle_id);
        if a.items.len() < plen || b.items.len() < plen || a.items[..plen] != b.items[..plen] {
            return Err(ScopeError(format!("{}: locked prefix changed", b.vehicle_id)));
        }
        if task.mode.is_resequence() {
            let tb = trips_of(&b.items);
            let ta = trips_of(&a.items);
            if tb != ta {
                return Err(ScopeError(format!(
                    "{}: re-sequence moved a job between trips",
                    b.vehicle_id
                )));
            }
        }
    }
    if task.mode.is_resequence() {
        let ub: BTreeSet<&String> = before.unassigned.iter().collect();
        let ua: BTreeSet<&String> = after.unassigned.iter().collect();
        if ub != ua {
            return Err(ScopeError("re-sequence changed the unassigned pool".into()));
        }
    }
    Ok(())
}
