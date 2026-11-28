//! HTTP API types (§5.5). Exported to TypeScript.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use ts_rs::TS;
use uuid::Uuid;
use vienna_scenarios::ScenarioInfo;
use vrp_domain::{
    Depot, DrivingRules, EditOp, EntryLabel, EvaluatedPlan, Job, Kpis, Location, Plan, Problem, Profile,
    Seconds, ShiftState, SolveMode, SolverCapabilities, Vehicle,
};

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SolverInfo {
    pub name: String,
    pub capabilities: SolverCapabilities,
}

/// `Problem` without the matrix.
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ProblemView {
    pub scenario_id: String,
    pub rules: DrivingRules,
    pub locations: Vec<Location>,
    pub depots: Vec<Depot>,
    pub vehicles: Vec<Vehicle>,
    pub jobs: Vec<Job>,
}

impl ProblemView {
    pub fn of(p: &Problem) -> Self {
        Self {
            scenario_id: p.scenario_id.clone(),
            rules: p.rules,
            locations: p.locations.clone(),
            depots: p.depots.clone(),
            vehicles: p.vehicles.clone(),
            jobs: p.jobs.clone(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PlanState {
    pub seq: u32,
    pub label: EntryLabel,
    pub can_undo: bool,
    pub can_redo: bool,
    pub problem_rev: u32,
    pub plan: Plan,
    pub shift: ShiftState,
    pub evaluated: EvaluatedPlan,
    pub baseline_kpis: Kpis,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct RunInfo {
    pub run_id: Uuid,
    pub solver: String,
    pub substituted_from: Option<String>,
    pub mode: SolveMode,
    pub time_limit_ms: u32,
    pub queue_position: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Limits {
    pub time_limits_ms: Vec<u32>,
    pub default_time_limit_ms: u32,
    pub max_injected: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SessionView {
    pub session_id: Uuid,
    pub scenario: ScenarioInfo,
    pub problem: ProblemView,
    pub state: PlanState,
    pub initial_clock: Seconds,
    pub active_run: Option<RunInfo>,
    pub solvers: Vec<SolverInfo>,
    pub limits: Limits,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CreateSessionRequest {
    pub scenario_id: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct EditRequest {
    pub base_seq: u32,
    pub op: EditOp,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct BaseSeqRequest {
    pub base_seq: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FreezeRequest {
    pub base_seq: u32,
    pub at: Seconds,
    #[serde(default)]
    pub breakdown_vehicle_id: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct InjectRequest {
    pub base_seq: u32,
    pub preset: String,
    pub lat: f64,
    pub lon: f64,
    pub at: Seconds,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct LegKey {
    pub profile: Profile,
    pub from: u32,
    pub to: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct GeometryRequest {
    pub legs: Vec<LegKey>,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct LegGeometry {
    pub profile: Profile,
    pub from: u32,
    pub to: u32,
    /// `[lon, lat]` pairs.
    pub coords: Vec<[f64; 2]>,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct GeometryResponse {
    pub geometries: Vec<LegGeometry>,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SolveRequest {
    pub base_seq: u32,
    pub mode: SolveMode,
    pub time_limit_ms: u32,
    #[serde(default)]
    pub solver: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct About {
    pub author_name: Option<String>,
    pub author_url: Option<String>,
    pub imprint_url: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Health {
    pub status: String,
    pub graph_version: String,
    pub store: String,
    pub solvers: Vec<SolverInfo>,
    pub about: About,
}

// ---- SSE payloads ----

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct QueuedEvent {
    pub position: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct StartedEvent {
    pub solver: String,
    pub substituted_from: Option<String>,
    /// Hard capabilities the requested engine lacked (empty without substitution).
    pub missing: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct IncumbentEvent {
    pub plan: Plan,
    pub evaluated: EvaluatedPlan,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CompletedEvent {
    pub applied: bool,
    /// `improved` | `not_better`
    pub reason: String,
    pub state: PlanState,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ErrorBody {
    pub code: String,
    pub message: String,
    pub detail: Option<serde_json::Value>,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ApiErrorBody {
    pub error: ErrorBody,
}

/// Map of label args, re-exported for callers that build labels.
pub type LabelArgs = BTreeMap<String, String>;
