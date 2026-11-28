//! Persistence (§5.7): `Store` with `MemStore` and `PgStore`.

use std::collections::{BTreeMap, HashMap};
use std::sync::Mutex;
use std::time::Duration;

use anyhow::{Context, Result};
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use sqlx::postgres::{PgPool, PgPoolOptions};
use uuid::Uuid;
use vrp_domain::{EntryLabel, Kpis, Plan, Problem, ShiftState, SolveMode};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EntryRecord {
    pub seq: u32,
    pub label: EntryLabel,
    /// `baseline` | `manual` | `solver` | `reset` | `freeze` | `inject`
    pub origin: String,
    pub problem_rev: u32,
    pub plan: Plan,
    pub shift: ShiftState,
    pub kpis: Kpis,
}

#[derive(Clone, Debug)]
pub struct SessionRecord {
    pub id: Uuid,
    pub scenario_id: String,
    pub graph_version: String,
    pub cursor: u32,
}

#[derive(Clone, Debug)]
pub struct RunRecord {
    pub id: Uuid,
    pub session_id: Uuid,
    pub solver: String,
    pub substituted_from: Option<String>,
    pub mode: SolveMode,
    pub time_limit_ms: u32,
    pub initial_cost: f64,
}

#[derive(Clone, Debug)]
pub struct RunResult {
    pub status: &'static str,
    pub generations: Option<u32>,
    pub final_cost: Option<f64>,
    pub applied: Option<bool>,
    pub result_seq: Option<u32>,
    pub convergence: Option<serde_json::Value>,
}

#[async_trait]
pub trait Store: Send + Sync + std::fmt::Debug {
    fn kind(&self) -> &'static str;
    /// Creates the session with problem revision 0 and entry 0.
    async fn create_session(&self, s: &SessionRecord, problem: &Problem, entry: &EntryRecord) -> Result<()>;
    /// Returns the session and touches `last_seen_at`.
    async fn get_session(&self, id: Uuid) -> Result<Option<SessionRecord>>;
    async fn list_entries(&self, id: Uuid) -> Result<Vec<EntryRecord>>;
    async fn list_problem_revs(&self, id: Uuid) -> Result<Vec<(u32, Problem)>>;
    /// Deletes entries above the cursor, inserts `entry`, moves the cursor to it and keeps at
    /// most `keep` entries (oldest non-baseline entries are dropped).
    async fn append_entry(&self, id: Uuid, entry: &EntryRecord, keep: usize) -> Result<()>;
    async fn set_cursor(&self, id: Uuid, seq: u32) -> Result<()>;
    async fn get_entry(&self, id: Uuid, seq: u32) -> Result<Option<EntryRecord>>;
    async fn put_problem_rev(&self, id: Uuid, rev: u32, problem: &Problem) -> Result<()>;
    async fn get_problem_rev(&self, id: Uuid, rev: u32) -> Result<Option<Problem>>;
    async fn insert_run(&self, run: &RunRecord) -> Result<()>;
    async fn finish_run(&self, id: Uuid, result: &RunResult) -> Result<()>;
    async fn delete_expired(&self, ttl: Duration) -> Result<u64>;
    async fn delete_other_graph_versions(&self, graph_version: &str) -> Result<u64>;
    async fn count_sessions(&self) -> Result<u64>;
}

// ---------------------------------------------------------------- memory

#[derive(Debug)]
struct MemSession {
    rec: SessionRecord,
    last_seen: DateTime<Utc>,
    problems: BTreeMap<u32, Problem>,
    entries: BTreeMap<u32, EntryRecord>,
}

#[derive(Debug, Default)]
pub struct MemStore {
    sessions: Mutex<HashMap<Uuid, MemSession>>,
    runs: Mutex<HashMap<Uuid, (RunRecord, Option<RunResult>)>>,
}

impl MemStore {
    pub fn new() -> Self {
        Self::default()
    }

    fn with<T>(&self, f: impl FnOnce(&mut HashMap<Uuid, MemSession>) -> T) -> Result<T> {
        let mut g = self
            .sessions
            .lock()
            .map_err(|_| anyhow::anyhow!("store lock poisoned"))?;
        Ok(f(&mut g))
    }
}

fn prune(entries: &mut BTreeMap<u32, EntryRecord>, keep: usize) {
    while entries.len() > keep {
        let Some(&oldest) = entries.keys().find(|k| **k != 0) else {
            break;
        };
        entries.remove(&oldest);
    }
}

#[async_trait]
impl Store for MemStore {
    fn kind(&self) -> &'static str {
        "memory"
    }

    async fn create_session(&self, s: &SessionRecord, problem: &Problem, entry: &EntryRecord) -> Result<()> {
        self.with(|m| {
            m.insert(
                s.id,
                MemSession {
                    rec: s.clone(),
                    last_seen: Utc::now(),
                    problems: BTreeMap::from([(0, problem.clone())]),
                    entries: BTreeMap::from([(entry.seq, entry.clone())]),
                },
            );
        })
    }

    async fn get_session(&self, id: Uuid) -> Result<Option<SessionRecord>> {
        self.with(|m| {
            m.get_mut(&id).map(|s| {
                s.last_seen = Utc::now();
                s.rec.clone()
            })
        })
    }

    async fn list_entries(&self, id: Uuid) -> Result<Vec<EntryRecord>> {
        self.with(|m| {
            m.get(&id)
                .map_or_else(Vec::new, |s| s.entries.values().cloned().collect())
        })
    }

    async fn list_problem_revs(&self, id: Uuid) -> Result<Vec<(u32, Problem)>> {
        self.with(|m| {
            m.get(&id).map_or_else(Vec::new, |s| {
                s.problems.iter().map(|(k, v)| (*k, v.clone())).collect()
            })
        })
    }

    async fn append_entry(&self, id: Uuid, entry: &EntryRecord, keep: usize) -> Result<()> {
        self.with(|m| {
            if let Some(s) = m.get_mut(&id) {
                let cursor = s.rec.cursor;
                s.entries.retain(|k, _| *k <= cursor);
                s.entries.insert(entry.seq, entry.clone());
                s.rec.cursor = entry.seq;
                prune(&mut s.entries, keep);
            }
        })
    }

    async fn set_cursor(&self, id: Uuid, seq: u32) -> Result<()> {
        self.with(|m| {
            if let Some(s) = m.get_mut(&id) {
                s.rec.cursor = seq;
            }
        })
    }

    async fn get_entry(&self, id: Uuid, seq: u32) -> Result<Option<EntryRecord>> {
        self.with(|m| m.get(&id).and_then(|s| s.entries.get(&seq).cloned()))
    }

    async fn put_problem_rev(&self, id: Uuid, rev: u32, problem: &Problem) -> Result<()> {
        self.with(|m| {
            if let Some(s) = m.get_mut(&id) {
                s.problems.insert(rev, problem.clone());
            }
        })
    }

    async fn get_problem_rev(&self, id: Uuid, rev: u32) -> Result<Option<Problem>> {
        self.with(|m| m.get(&id).and_then(|s| s.problems.get(&rev).cloned()))
    }

    async fn insert_run(&self, run: &RunRecord) -> Result<()> {
        let mut g = self
            .runs
            .lock()
            .map_err(|_| anyhow::anyhow!("store lock poisoned"))?;
        g.insert(run.id, (run.clone(), None));
        Ok(())
    }

    async fn finish_run(&self, id: Uuid, result: &RunResult) -> Result<()> {
        let mut g = self
            .runs
            .lock()
            .map_err(|_| anyhow::anyhow!("store lock poisoned"))?;
        if let Some(r) = g.get_mut(&id) {
            r.1 = Some(result.clone());
        }
        Ok(())
    }

    async fn delete_expired(&self, ttl: Duration) -> Result<u64> {
        let cutoff =
            Utc::now() - chrono::Duration::from_std(ttl).unwrap_or_else(|_| chrono::Duration::days(1));
        self.with(|m| {
            let before = m.len();
            m.retain(|_, s| s.last_seen > cutoff);
            u64::try_from(before - m.len()).unwrap_or(0)
        })
    }

    async fn delete_other_graph_versions(&self, graph_version: &str) -> Result<u64> {
        self.with(|m| {
            let before = m.len();
            m.retain(|_, s| s.rec.graph_version == graph_version);
            u64::try_from(before - m.len()).unwrap_or(0)
        })
    }

    async fn count_sessions(&self) -> Result<u64> {
        self.with(|m| u64::try_from(m.len()).unwrap_or(0))
    }
}

// ---------------------------------------------------------------- postgres

#[derive(Debug, Clone)]
pub struct PgStore {
    pool: PgPool,
}

fn i32_of(v: u32) -> i32 {
    i32::try_from(v).unwrap_or(i32::MAX)
}

fn u32_of(v: i32) -> u32 {
    u32::try_from(v).unwrap_or(0)
}

impl PgStore {
    pub async fn connect(url: &str) -> Result<Self> {
        let pool = PgPoolOptions::new()
            .max_connections(8)
            .acquire_timeout(Duration::from_secs(5))
            .connect(url)
            .await
            .context("connecting to PostgreSQL")?;
        sqlx::migrate!("../../migrations")
            .run(&pool)
            .await
            .context("running migrations")?;
        Ok(Self { pool })
    }

    fn entry_of(row: &sqlx::postgres::PgRow) -> Result<EntryRecord> {
        Ok(EntryRecord {
            seq: u32_of(row.try_get("seq")?),
            label: serde_json::from_value(row.try_get("label")?)?,
            origin: row.try_get("origin")?,
            problem_rev: u32_of(row.try_get("problem_rev")?),
            plan: serde_json::from_value(row.try_get("plan")?)?,
            shift: serde_json::from_value(row.try_get("shift")?)?,
            kpis: serde_json::from_value(row.try_get("kpis")?)?,
        })
    }

    async fn insert_entry(tx: &mut sqlx::PgConnection, id: Uuid, e: &EntryRecord) -> Result<()> {
        sqlx::query(
            "INSERT INTO plan_entries (session_id, seq, label, origin, problem_rev, plan, shift, kpis)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(id)
        .bind(i32_of(e.seq))
        .bind(serde_json::to_value(&e.label)?)
        .bind(&e.origin)
        .bind(i32_of(e.problem_rev))
        .bind(serde_json::to_value(&e.plan)?)
        .bind(serde_json::to_value(&e.shift)?)
        .bind(serde_json::to_value(&e.kpis)?)
        .execute(tx)
        .await?;
        Ok(())
    }
}

#[async_trait]
impl Store for PgStore {
    fn kind(&self) -> &'static str {
        "postgres"
    }

    async fn create_session(&self, s: &SessionRecord, problem: &Problem, entry: &EntryRecord) -> Result<()> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("INSERT INTO sessions (id, scenario_id, graph_version, cursor) VALUES ($1, $2, $3, $4)")
            .bind(s.id)
            .bind(&s.scenario_id)
            .bind(&s.graph_version)
            .bind(i32_of(s.cursor))
            .execute(&mut *tx)
            .await?;
        sqlx::query("INSERT INTO session_problems (session_id, rev, problem) VALUES ($1, 0, $2)")
            .bind(s.id)
            .bind(serde_json::to_value(problem)?)
            .execute(&mut *tx)
            .await?;
        Self::insert_entry(&mut tx, s.id, entry).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn get_session(&self, id: Uuid) -> Result<Option<SessionRecord>> {
        let row = sqlx::query(
            "UPDATE sessions SET last_seen_at = now() WHERE id = $1
             RETURNING id, scenario_id, graph_version, cursor",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        row.map(|r| -> Result<SessionRecord> {
            Ok(SessionRecord {
                id: r.try_get("id")?,
                scenario_id: r.try_get("scenario_id")?,
                graph_version: r.try_get("graph_version")?,
                cursor: u32_of(r.try_get("cursor")?),
            })
        })
        .transpose()
    }

    async fn list_entries(&self, id: Uuid) -> Result<Vec<EntryRecord>> {
        let rows = sqlx::query(
            "SELECT seq, label, origin, problem_rev, plan, shift, kpis FROM plan_entries
             WHERE session_id = $1 ORDER BY seq",
        )
        .bind(id)
        .fetch_all(&self.pool)
        .await?;
        rows.iter().map(Self::entry_of).collect()
    }

    async fn list_problem_revs(&self, id: Uuid) -> Result<Vec<(u32, Problem)>> {
        let rows =
            sqlx::query("SELECT rev, problem FROM session_problems WHERE session_id = $1 ORDER BY rev")
                .bind(id)
                .fetch_all(&self.pool)
                .await?;
        rows.iter()
            .map(|r| {
                Ok((
                    u32_of(r.try_get("rev")?),
                    serde_json::from_value(r.try_get("problem")?)?,
                ))
            })
            .collect()
    }

    async fn append_entry(&self, id: Uuid, entry: &EntryRecord, keep: usize) -> Result<()> {
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "DELETE FROM plan_entries WHERE session_id = $1
             AND seq > (SELECT cursor FROM sessions WHERE id = $1)",
        )
        .bind(id)
        .execute(&mut *tx)
        .await?;
        Self::insert_entry(&mut tx, id, entry).await?;
        sqlx::query("UPDATE sessions SET cursor = $2, last_seen_at = now() WHERE id = $1")
            .bind(id)
            .bind(i32_of(entry.seq))
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "DELETE FROM plan_entries WHERE session_id = $1 AND seq IN (
                SELECT seq FROM plan_entries WHERE session_id = $1 AND seq > 0
                ORDER BY seq LIMIT GREATEST(0, (SELECT count(*) FROM plan_entries WHERE session_id = $1) - $2))",
        )
        .bind(id)
        .bind(i64::try_from(keep).unwrap_or(i64::MAX))
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    async fn set_cursor(&self, id: Uuid, seq: u32) -> Result<()> {
        sqlx::query("UPDATE sessions SET cursor = $2, last_seen_at = now() WHERE id = $1")
            .bind(id)
            .bind(i32_of(seq))
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    async fn get_entry(&self, id: Uuid, seq: u32) -> Result<Option<EntryRecord>> {
        let row = sqlx::query(
            "SELECT seq, label, origin, problem_rev, plan, shift, kpis FROM plan_entries
             WHERE session_id = $1 AND seq = $2",
        )
        .bind(id)
        .bind(i32_of(seq))
        .fetch_optional(&self.pool)
        .await?;
        row.as_ref().map(Self::entry_of).transpose()
    }

    async fn put_problem_rev(&self, id: Uuid, rev: u32, problem: &Problem) -> Result<()> {
        sqlx::query(
            "INSERT INTO session_problems (session_id, rev, problem) VALUES ($1, $2, $3)
             ON CONFLICT (session_id, rev) DO UPDATE SET problem = EXCLUDED.problem",
        )
        .bind(id)
        .bind(i32_of(rev))
        .bind(serde_json::to_value(problem)?)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn get_problem_rev(&self, id: Uuid, rev: u32) -> Result<Option<Problem>> {
        let row = sqlx::query("SELECT problem FROM session_problems WHERE session_id = $1 AND rev = $2")
            .bind(id)
            .bind(i32_of(rev))
            .fetch_optional(&self.pool)
            .await?;
        row.map(|r| -> Result<Problem> { Ok(serde_json::from_value(r.try_get("problem")?)?) })
            .transpose()
    }

    async fn insert_run(&self, run: &RunRecord) -> Result<()> {
        sqlx::query(
            "INSERT INTO optimization_runs (id, session_id, solver, substituted_from, mode, status, time_limit_ms, initial_cost)
             VALUES ($1, $2, $3, $4, $5, 'queued', $6, $7)",
        )
        .bind(run.id)
        .bind(run.session_id)
        .bind(&run.solver)
        .bind(&run.substituted_from)
        .bind(serde_json::to_value(&run.mode)?)
        .bind(i32_of(run.time_limit_ms))
        .bind(run.initial_cost)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn finish_run(&self, id: Uuid, r: &RunResult) -> Result<()> {
        sqlx::query(
            "UPDATE optimization_runs SET status = $2, generations = $3, final_cost = $4, applied = $5,
             result_seq = $6, convergence = $7, finished_at = now() WHERE id = $1",
        )
        .bind(id)
        .bind(r.status)
        .bind(r.generations.map(i32_of))
        .bind(r.final_cost)
        .bind(r.applied)
        .bind(r.result_seq.map(i32_of))
        .bind(&r.convergence)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn delete_expired(&self, ttl: Duration) -> Result<u64> {
        let secs = f64::from(u32::try_from(ttl.as_secs()).unwrap_or(u32::MAX));
        let r = sqlx::query("DELETE FROM sessions WHERE last_seen_at < now() - make_interval(secs => $1)")
            .bind(secs)
            .execute(&self.pool)
            .await?;
        Ok(r.rows_affected())
    }

    async fn delete_other_graph_versions(&self, graph_version: &str) -> Result<u64> {
        let r = sqlx::query("DELETE FROM sessions WHERE graph_version <> $1")
            .bind(graph_version)
            .execute(&self.pool)
            .await?;
        Ok(r.rows_affected())
    }

    async fn count_sessions(&self) -> Result<u64> {
        let n: i64 = sqlx::query_scalar("SELECT count(*) FROM sessions")
            .fetch_one(&self.pool)
            .await?;
        Ok(u64::try_from(n).unwrap_or(0))
    }
}
