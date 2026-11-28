//! Shared application state and the in-memory session cache (write-through to the store).

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

use bytes::Bytes;
use uuid::Uuid;
use vienna_routing::{Districts, Router};
use vienna_scenarios::Scenario;
use vrp_domain::{EntryLabel, Kpis, Plan, Problem, ShiftState, VrpSolver, evaluate};

use crate::config::Config;
use crate::error::{ApiError, ApiResult};
use crate::guards::RateLimiter;
use crate::runs::RunManager;
use crate::store::{EntryRecord, SessionRecord, Store};
use crate::views::{Limits, PlanState, ProblemView, RunInfo, SessionView, SolverInfo};

pub const TIME_LIMITS_MS: [u32; 4] = [2000, 5000, 10_000, 30_000];
pub const DEFAULT_TIME_LIMIT_MS: u32 = 10_000;
pub const MAX_INJECTED: u32 = 12;
pub const MAX_HISTORY: usize = 200;

/// Large baked blobs, loaded once at startup.
#[derive(Clone, Debug, Default)]
pub struct Blobs {
    pub pmtiles: Option<Bytes>,
    pub districts_geojson: Option<Bytes>,
}

#[derive(Debug)]
pub struct Session {
    pub id: Uuid,
    pub scenario_id: String,
    pub problems: BTreeMap<u32, Arc<Problem>>,
    /// Ascending by seq.
    pub entries: Vec<EntryRecord>,
    pub cursor: u32,
    pub active_run: Option<RunInfo>,
}

impl Session {
    pub fn current(&self) -> ApiResult<&EntryRecord> {
        self.entries
            .iter()
            .find(|e| e.seq == self.cursor)
            .ok_or_else(|| ApiError::internal("history cursor points nowhere"))
    }

    pub fn problem(&self, rev: u32) -> ApiResult<Arc<Problem>> {
        self.problems
            .get(&rev)
            .cloned()
            .ok_or_else(|| ApiError::internal(format!("problem revision {rev} missing")))
    }

    pub fn next_seq(&self) -> u32 {
        self.entries.iter().map(|e| e.seq).max().unwrap_or(0) + 1
    }

    pub fn next_rev(&self) -> u32 {
        self.problems.keys().max().copied().unwrap_or(0) + 1
    }

    pub fn check_base(&self, base_seq: u32) -> ApiResult<()> {
        if self.active_run.is_some() {
            return Err(ApiError::solving());
        }
        if base_seq != self.cursor {
            return Err(ApiError::stale());
        }
        Ok(())
    }

    /// Append in memory with the same truncation rules as the store.
    pub fn push_entry(&mut self, e: EntryRecord) {
        let cursor = self.cursor;
        self.entries.retain(|x| x.seq <= cursor);
        self.cursor = e.seq;
        self.entries.push(e);
        while self.entries.len() > MAX_HISTORY {
            if let Some(i) = self.entries.iter().position(|x| x.seq != 0) {
                self.entries.remove(i);
            } else {
                break;
            }
        }
    }

    pub fn plan_state(&self) -> ApiResult<PlanState> {
        let e = self.current()?;
        let p = self.problem(e.problem_rev)?;
        let idx = self
            .entries
            .iter()
            .position(|x| x.seq == self.cursor)
            .unwrap_or(0);
        Ok(PlanState {
            seq: e.seq,
            label: e.label.clone(),
            can_undo: idx > 0,
            can_redo: idx + 1 < self.entries.len(),
            problem_rev: e.problem_rev,
            plan: e.plan.clone(),
            shift: e.shift.clone(),
            evaluated: evaluate(&p, &e.plan, &e.shift),
            baseline_kpis: self
                .entries
                .first()
                .map_or_else(Kpis::default, |b| b.kpis.clone()),
        })
    }
}

pub type SessionHandle = Arc<tokio::sync::Mutex<Session>>;

#[derive(Debug)]
pub struct AppState {
    pub cfg: Config,
    pub router: Arc<dyn Router>,
    pub districts: Districts,
    pub scenarios: Vec<Scenario>,
    pub store: Arc<dyn Store>,
    pub sessions: Mutex<HashMap<Uuid, SessionHandle>>,
    /// Last access per cached session, for evicting idle cache entries.
    pub seen: Mutex<HashMap<Uuid, std::time::Instant>>,
    pub runs: RunManager,
    pub engines: Vec<Arc<dyn VrpSolver>>,
    pub blobs: Blobs,
    pub geometry: crate::geometry::GeometryCache,
    pub rate: RateLimiter,
}

impl AppState {
    pub fn graph_version(&self) -> &str {
        self.router.graph_version()
    }

    pub fn solvers(&self) -> Vec<SolverInfo> {
        self.engines
            .iter()
            .map(|e| SolverInfo {
                name: e.name().to_owned(),
                capabilities: e.capabilities(),
            })
            .collect()
    }

    pub fn engine(&self, name: &str) -> Option<Arc<dyn VrpSolver>> {
        self.engines.iter().find(|e| e.name() == name).cloned()
    }

    pub fn scenario(&self, id: &str) -> Option<&Scenario> {
        self.scenarios.iter().find(|s| s.info.id == id)
    }

    pub fn limits() -> Limits {
        Limits {
            time_limits_ms: TIME_LIMITS_MS.to_vec(),
            default_time_limit_ms: DEFAULT_TIME_LIMIT_MS,
            max_injected: MAX_INJECTED,
        }
    }

    pub fn view(&self, s: &Session) -> ApiResult<SessionView> {
        let scenario = self
            .scenario(&s.scenario_id)
            .ok_or_else(|| ApiError::not_found("scenario"))?;
        let state = s.plan_state()?;
        let problem = s.problem(state.problem_rev)?;
        Ok(SessionView {
            session_id: s.id,
            scenario: scenario.info.clone(),
            problem: ProblemView::of(&problem),
            state,
            initial_clock: scenario.initial_clock,
            active_run: s.active_run.clone(),
            solvers: self.solvers(),
            limits: Self::limits(),
        })
    }

    /// New session from a scenario; stored with problem rev 0 and entry 0.
    pub async fn create_session(&self, scenario_id: &str) -> ApiResult<SessionHandle> {
        let sc = self
            .scenario(scenario_id)
            .ok_or_else(|| ApiError::not_found("scenario"))?;
        let id = Uuid::new_v4();
        let kpis = evaluate(&sc.problem, &sc.baseline, &sc.shift).kpis;
        let entry = EntryRecord {
            seq: 0,
            label: EntryLabel::new("baseline", &[]),
            origin: "baseline".into(),
            problem_rev: 0,
            plan: sc.baseline.clone(),
            shift: sc.shift.clone(),
            kpis,
        };
        let rec = SessionRecord {
            id,
            scenario_id: scenario_id.to_owned(),
            graph_version: self.graph_version().to_owned(),
            cursor: 0,
        };
        self.store.create_session(&rec, &sc.problem, &entry).await?;
        let s = Session {
            id,
            scenario_id: scenario_id.to_owned(),
            problems: BTreeMap::from([(0, Arc::new(sc.problem.clone()))]),
            entries: vec![entry],
            cursor: 0,
            active_run: None,
        };
        let h = Arc::new(tokio::sync::Mutex::new(s));
        if let Ok(mut m) = self.sessions.lock() {
            m.insert(id, h.clone());
        }
        if let Ok(mut seen) = self.seen.lock() {
            seen.insert(id, std::time::Instant::now());
        }
        Ok(h)
    }

    /// Cached session, loaded from the store on a miss. 404 if unknown, expired or stale.
    pub async fn session(&self, id: Uuid) -> ApiResult<SessionHandle> {
        let rec = self.store.get_session(id).await?;
        let Some(rec) = rec.filter(|r| r.graph_version == self.graph_version()) else {
            if let Ok(mut m) = self.sessions.lock() {
                m.remove(&id);
            }
            return Err(ApiError::not_found("session"));
        };
        if let Ok(mut seen) = self.seen.lock() {
            seen.insert(id, std::time::Instant::now());
        }
        if let Some(h) = self.sessions.lock().ok().and_then(|m| m.get(&id).cloned()) {
            return Ok(h);
        }
        if self.scenario(&rec.scenario_id).is_none() {
            return Err(ApiError::not_found("session"));
        }
        let entries = self.store.list_entries(id).await?;
        let problems = self.store.list_problem_revs(id).await?;
        if entries.is_empty() || problems.is_empty() {
            return Err(ApiError::not_found("session"));
        }
        let s = Session {
            id,
            scenario_id: rec.scenario_id,
            problems: problems.into_iter().map(|(r, p)| (r, Arc::new(p))).collect(),
            entries,
            cursor: rec.cursor,
            active_run: None,
        };
        let h = Arc::new(tokio::sync::Mutex::new(s));
        if let Ok(mut m) = self.sessions.lock() {
            return Ok(m.entry(id).or_insert(h).clone());
        }
        Ok(h)
    }

    /// Adds a history entry to the session and the store.
    pub async fn commit(
        &self,
        s: &mut Session,
        label: EntryLabel,
        origin: &str,
        problem_rev: u32,
        plan: Plan,
        shift: ShiftState,
    ) -> ApiResult<()> {
        let p = s.problem(problem_rev)?;
        let kpis = evaluate(&p, &plan, &shift).kpis;
        let e = EntryRecord {
            seq: s.next_seq(),
            label,
            origin: origin.to_owned(),
            problem_rev,
            plan,
            shift,
            kpis,
        };
        self.store.append_entry(s.id, &e, MAX_HISTORY).await?;
        s.push_entry(e);
        Ok(())
    }

    /// Drops cache entries idle for longer than `ttl`.
    pub fn evict_idle(&self, ttl: std::time::Duration) {
        let idle: Vec<Uuid> = self.seen.lock().map_or_else(
            |_| Vec::new(),
            |seen| {
                seen.iter()
                    .filter(|(_, t)| t.elapsed() >= ttl)
                    .map(|(id, _)| *id)
                    .collect()
            },
        );
        if let (Ok(mut m), Ok(mut seen)) = (self.sessions.lock(), self.seen.lock()) {
            for id in idle {
                m.remove(&id);
                seen.remove(&id);
            }
        }
    }
}
