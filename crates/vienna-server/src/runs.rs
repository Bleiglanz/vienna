//! Solve runs: global FIFO queue with solve slots, observer → SSE events, apply rule (§5.5).

use std::collections::HashMap;
use std::ops::ControlFlow;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::response::sse::Event;
use futures_util::Stream;
use serde::Serialize;
use tokio::sync::{Semaphore, broadcast};
use tokio_stream::StreamExt;
use tokio_stream::wrappers::BroadcastStream;
use uuid::Uuid;
use vrp_domain::pipeline;
use vrp_domain::{
    EntryLabel, Plan, Problem, ProgressTick, ShiftState, SolveObserver, SolveTask, VrpSolver, evaluate,
    place_breaks,
};

use crate::state::{AppState, SessionHandle};
use crate::store::RunResult;
use crate::views::{CompletedEvent, ErrorBody, IncumbentEvent, QueuedEvent, RunInfo, StartedEvent};

#[derive(Clone, Debug)]
pub struct SseItem {
    pub event: &'static str,
    pub data: Arc<String>,
}

impl SseItem {
    fn new(event: &'static str, data: &impl Serialize) -> Self {
        Self {
            event,
            data: Arc::new(serde_json::to_string(data).unwrap_or_else(|_| "{}".into())),
        }
    }

    pub fn to_event(&self) -> Event {
        Event::default().event(self.event).data(self.data.as_str())
    }

    pub const fn terminal(&self) -> bool {
        matches!(self.event.as_bytes(), b"completed" | b"failed")
    }
}

#[derive(Debug, Default)]
struct Log {
    replay: Vec<SseItem>,
    incumbent: Option<SseItem>,
    terminal: Option<SseItem>,
}

#[derive(Debug)]
pub struct RunHandle {
    pub info: RunInfo,
    pub session_id: Uuid,
    pub cancel: AtomicBool,
    log: Mutex<Log>,
    tx: broadcast::Sender<SseItem>,
    convergence: Mutex<Vec<(u32, f64)>>,
}

impl RunHandle {
    fn push(&self, item: SseItem) {
        if let Ok(mut l) = self.log.lock() {
            match item.event {
                "incumbent" => l.incumbent = Some(item.clone()),
                "completed" | "failed" => l.terminal = Some(item.clone()),
                _ => l.replay.push(item.clone()),
            }
            let _ = self.tx.send(item);
        }
    }

    /// Replay everything so far, then live events; ends after the terminal event.
    pub fn subscribe(&self) -> impl Stream<Item = SseItem> + Send + use<> {
        let (replay, rx) = match self.log.lock() {
            Ok(l) => {
                let mut items = l.replay.clone();
                items.extend(l.incumbent.clone());
                items.extend(l.terminal.clone());
                (items, self.tx.subscribe())
            }
            Err(_) => (Vec::new(), self.tx.subscribe()),
        };
        let live = BroadcastStream::new(rx);
        let state = (std::collections::VecDeque::from(replay), live, false);
        futures_util::stream::unfold(state, |(mut replay, mut live, done)| async move {
            if done {
                return None;
            }
            let item = if let Some(i) = replay.pop_front() {
                i
            } else {
                loop {
                    match live.next().await {
                        Some(Ok(i)) => break i,
                        Some(Err(_)) => {} // lagged: skip
                        None => return None,
                    }
                }
            };
            let done = item.terminal();
            Some((item, (replay, live, done)))
        })
    }
}

#[derive(Debug)]
pub struct RunManager {
    slots: Arc<Semaphore>,
    waiting: AtomicUsize,
    runs: Mutex<HashMap<Uuid, Arc<RunHandle>>>,
}

impl RunManager {
    pub fn new(slots: usize) -> Self {
        Self {
            slots: Arc::new(Semaphore::new(slots)),
            waiting: AtomicUsize::new(0),
            runs: Mutex::new(HashMap::new()),
        }
    }

    pub fn waiting(&self) -> usize {
        self.waiting.load(Ordering::SeqCst)
    }

    pub fn get(&self, id: Uuid) -> Option<Arc<RunHandle>> {
        self.runs.lock().ok().and_then(|m| m.get(&id).cloned())
    }

    pub fn register(&self, info: RunInfo, session_id: Uuid) -> Arc<RunHandle> {
        let (tx, _) = broadcast::channel(256);
        let h = Arc::new(RunHandle {
            info,
            session_id,
            cancel: AtomicBool::new(false),
            log: Mutex::new(Log::default()),
            tx,
            convergence: Mutex::new(Vec::new()),
        });
        if let Ok(mut m) = self.runs.lock() {
            // keep finished runs for a while so late subscribers get the replay
            if m.len() > 1000 {
                m.retain(|_, r| r.log.lock().is_ok_and(|l| l.terminal.is_none()));
            }
            m.insert(h.info.run_id, h.clone());
        }
        h
    }
}

struct RunObserver {
    handle: Arc<RunHandle>,
    problem: Arc<Problem>,
    shift: ShiftState,
    t0: Instant,
    last_progress: Mutex<Option<Instant>>,
    last_incumbent: Mutex<Option<Instant>>,
}

fn due(slot: &Mutex<Option<Instant>>, every: Duration) -> bool {
    let Ok(mut l) = slot.lock() else { return false };
    if l.is_some_and(|t| t.elapsed() < every) {
        return false;
    }
    *l = Some(Instant::now());
    true
}

impl SolveObserver for RunObserver {
    fn on_progress(&self, mut tick: ProgressTick) -> ControlFlow<()> {
        if self.handle.cancel.load(Ordering::SeqCst) {
            return ControlFlow::Break(());
        }
        if due(&self.last_progress, Duration::from_millis(150)) {
            tick.elapsed_ms = u32::try_from(self.t0.elapsed().as_millis()).unwrap_or(u32::MAX);
            if let Ok(mut c) = self.handle.convergence.lock() {
                c.push((tick.elapsed_ms, tick.best_cost));
            }
            self.handle.push(SseItem::new("progress", &tick));
        }
        ControlFlow::Continue(())
    }

    fn on_incumbent(&self, plan: &Plan) {
        if !due(&self.last_incumbent, Duration::from_millis(400)) {
            return;
        }
        let mut plan = plan.clone();
        for r in &mut plan.routes {
            r.items = place_breaks(&self.problem, &r.vehicle_id, &r.items, &self.shift);
        }
        let evaluated = evaluate(&self.problem, &plan, &self.shift);
        self.handle
            .push(SseItem::new("incumbent", &IncumbentEvent { plan, evaluated }));
    }

    fn cancelled(&self) -> bool {
        self.handle.cancel.load(Ordering::SeqCst)
    }
}

/// Everything a run needs, decided by the solve handler.
#[derive(Debug)]
pub struct RunJob {
    pub app: Arc<AppState>,
    pub session: SessionHandle,
    pub handle: Arc<RunHandle>,
    pub engine: Arc<dyn VrpSolver>,
    pub task: SolveTask,
    pub missing: Vec<String>,
    pub base_seq: u32,
    pub problem_rev: u32,
}

#[allow(clippy::too_many_lines)] // queue → engine → apply → events reads best as one sequence
pub async fn execute(job: RunJob) {
    let RunJob {
        app,
        session,
        handle,
        engine,
        task,
        missing,
        base_seq,
        problem_rev,
    } = job;
    let rm = &app.runs;
    // queue
    let permit = if let Ok(p) = rm.slots.clone().try_acquire_owned() {
        p
    } else {
        let pos = rm.waiting.fetch_add(1, Ordering::SeqCst) + 1;
        handle.push(SseItem::new(
            "queued",
            &QueuedEvent {
                position: u32::try_from(pos).unwrap_or(u32::MAX),
            },
        ));
        let p = rm.slots.clone().acquire_owned().await;
        rm.waiting.fetch_sub(1, Ordering::SeqCst);
        match p {
            Ok(p) => p,
            Err(e) => {
                fail(&app, &session, &handle, &e.to_string()).await;
                return;
            }
        }
    };
    handle.push(SseItem::new(
        "started",
        &StartedEvent {
            solver: handle.info.solver.clone(),
            substituted_from: handle.info.substituted_from.clone(),
            missing,
        },
    ));
    let observer = RunObserver {
        handle: handle.clone(),
        problem: task.problem.clone(),
        shift: task.shift.clone(),
        t0: Instant::now(),
        last_progress: Mutex::new(None),
        last_incumbent: Mutex::new(None),
    };
    let current_kpis = evaluate(&task.problem, &task.current, &task.shift).kpis;
    let result = tokio::task::spawn_blocking(move || pipeline::run(engine.as_ref(), &task, &observer)).await;
    drop(permit);
    let out = match result {
        Ok(Ok(out)) => out,
        Ok(Err(e)) => return fail(&app, &session, &handle, &e.to_string()).await,
        Err(e) => return fail(&app, &session, &handle, &format!("solver task failed: {e}")).await,
    };
    let applied = pipeline::better_or_equal(&out.kpis, &current_kpis);
    let mut s = session.lock().await;
    s.active_run = None;
    let mut result_seq = None;
    if applied && s.cursor == base_seq {
        let mode = handle.info.mode.name();
        let secs = (handle.info.time_limit_ms / 1000).to_string();
        let label = EntryLabel::new(
            "optimize",
            &[
                ("solver", handle.info.solver.as_str()),
                ("mode", mode),
                ("seconds", secs.as_str()),
            ],
        );
        let shift = s
            .current()
            .map_or_else(|_| ShiftState::default(), |e| e.shift.clone());
        if let Err(e) = app
            .commit(&mut s, label, "solver", problem_rev, out.plan.clone(), shift)
            .await
        {
            drop(s);
            return fail(&app, &session, &handle, &e.message).await;
        }
        result_seq = Some(s.cursor);
    }
    let state = match s.plan_state() {
        Ok(st) => st,
        Err(e) => {
            drop(s);
            return fail(&app, &session, &handle, &e.message).await;
        }
    };
    drop(s);
    let reason = if result_seq.is_some() {
        "improved"
    } else {
        "not_better"
    };
    handle.push(SseItem::new(
        "completed",
        &CompletedEvent {
            applied: result_seq.is_some(),
            reason: reason.to_owned(),
            state,
        },
    ));
    let convergence = handle.convergence.lock().ok().map(|c| serde_json::json!(*c));
    let _ = app
        .store
        .finish_run(
            handle.info.run_id,
            &RunResult {
                status: "completed",
                generations: Some(out.generations),
                final_cost: Some(out.kpis.total_cost),
                applied: Some(result_seq.is_some()),
                result_seq,
                convergence,
            },
        )
        .await;
}

async fn fail(app: &AppState, session: &SessionHandle, handle: &RunHandle, message: &str) {
    tracing::warn!(run = %handle.info.run_id, "run failed: {message}");
    session.lock().await.active_run = None;
    handle.push(SseItem::new(
        "failed",
        &ErrorBody {
            code: "solve_failed".into(),
            message: message.to_owned(),
            detail: None,
        },
    ));
    let _ = app
        .store
        .finish_run(
            handle.info.run_id,
            &RunResult {
                status: "failed",
                generations: None,
                final_cost: None,
                applied: None,
                result_seq: None,
                convergence: None,
            },
        )
        .await;
}
