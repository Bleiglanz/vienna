//! `/api/v1` handlers (§5.5).

use std::convert::Infallible;
use std::sync::Arc;
use std::time::Duration;

use axum::Json;
use axum::extract::{FromRequestParts, Path, State};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::sse::{KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use futures_util::Stream;
use tokio_stream::StreamExt;
use uuid::Uuid;
use vienna_scenarios::{InjectError, ScenarioInfo, inject_rush};
use vrp_domain::{EntryLabel, GeoPoint, JobKind, SolveMode, SolveTask, apply_edit, freeze};

use crate::error::{ApiError, ApiResult};
use crate::guards::client_ip;
use crate::runs::{RunJob, execute};
use crate::state::{AppState, MAX_INJECTED, TIME_LIMITS_MS};
use crate::store::RunRecord;
use crate::views::{
    About, ApiErrorBody, BaseSeqRequest, CreateSessionRequest, EditRequest, FreezeRequest, GeometryRequest,
    GeometryResponse, Health, InjectRequest, PlanState, RunInfo, SessionView, SolveRequest,
};

pub type App = State<Arc<AppState>>;

#[utoipa::path(get, path = "/api/v1/health", tag = "meta", responses((status = 200, body = Health)))]
pub async fn health(State(app): App) -> Json<Health> {
    Json(Health {
        status: "ok".into(),
        graph_version: app.graph_version().to_owned(),
        store: app.store.kind().to_owned(),
        solvers: app.solvers(),
        about: About {
            author_name: app.cfg.author_name.clone(),
            author_url: app.cfg.author_url.clone(),
            imprint_url: app.cfg.imprint_url.clone(),
            contact_email: app.cfg.contact_email.clone(),
        },
    })
}

#[utoipa::path(get, path = "/api/v1/scenarios", tag = "meta", responses((status = 200, body = Vec<Object>, description = "ScenarioInfo list")))]
pub async fn scenarios(State(app): App) -> Json<Vec<ScenarioInfo>> {
    Json(app.scenarios.iter().map(|s| s.info.clone()).collect())
}

/// Client IP for rate limiting (never logged).
#[derive(Debug)]
pub struct ClientIp(pub std::net::IpAddr);

impl FromRequestParts<Arc<AppState>> for ClientIp {
    type Rejection = Infallible;

    fn from_request_parts(
        parts: &mut Parts,
        app: &Arc<AppState>,
    ) -> impl std::future::Future<Output = Result<Self, Self::Rejection>> + Send {
        let headers = parts.headers.clone();
        let ip = client_ip(parts, &headers, app.cfg.trust_proxy);
        std::future::ready(Ok(Self(ip)))
    }
}

#[utoipa::path(post, path = "/api/v1/sessions", tag = "sessions", request_body = CreateSessionRequest, responses((status = 200, body = SessionView), (status = 429, body = ApiErrorBody)))]
pub async fn create_session(
    State(app): App,
    ip: ClientIp,
    Json(req): Json<CreateSessionRequest>,
) -> ApiResult<Json<SessionView>> {
    if !app.rate.allow(ip.0) {
        return Err(ApiError::new(
            StatusCode::TOO_MANY_REQUESTS,
            "rate_limited",
            "too many new sessions; wait a minute",
        ));
    }
    if app.store.count_sessions().await? >= app.cfg.max_sessions {
        return Err(ApiError::new(
            StatusCode::TOO_MANY_REQUESTS,
            "busy",
            "the demo is at capacity; try again later",
        ));
    }
    let h = app.create_session(&req.scenario_id).await?;
    let s = h.lock().await;
    Ok(Json(app.view(&s)?))
}

#[utoipa::path(get, path = "/api/v1/sessions/{id}", tag = "sessions", params(("id" = Uuid, Path, description = "session id")), responses((status = 200, body = SessionView), (status = 404, body = ApiErrorBody)))]
pub async fn get_session(State(app): App, Path(id): Path<Uuid>) -> ApiResult<Json<SessionView>> {
    let h = app.session(id).await?;
    let s = h.lock().await;
    Ok(Json(app.view(&s)?))
}

#[utoipa::path(post, path = "/api/v1/sessions/{id}/edit", tag = "plan", params(("id" = Uuid, Path, description = "session id")), request_body = EditRequest, responses((status = 200, body = PlanState), (status = 404, body = ApiErrorBody), (status = 409, body = ApiErrorBody), (status = 422, body = ApiErrorBody)))]
pub async fn edit(
    State(app): App,
    Path(id): Path<Uuid>,
    Json(req): Json<EditRequest>,
) -> ApiResult<Json<PlanState>> {
    let h = app.session(id).await?;
    let mut s = h.lock().await;
    s.check_base(req.base_seq)?;
    let cur = s.current()?.clone();
    let p = s.problem(cur.problem_rev)?;
    let (plan, shift, label) = apply_edit(&p, &cur.plan, &cur.shift, &req.op)?;
    app.commit(&mut s, label, "manual", cur.problem_rev, plan, shift)
        .await?;
    Ok(Json(s.plan_state()?))
}

async fn move_cursor(app: &AppState, id: Uuid, base_seq: u32, forward: bool) -> ApiResult<Json<PlanState>> {
    let h = app.session(id).await?;
    let mut s = h.lock().await;
    s.check_base(base_seq)?;
    let idx = s.entries.iter().position(|e| e.seq == s.cursor).unwrap_or(0);
    let target = if forward {
        s.entries.get(idx + 1)
    } else {
        idx.checked_sub(1).and_then(|i| s.entries.get(i))
    };
    let Some(target) = target.map(|e| e.seq) else {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            "nothing_to_do",
            "nothing to undo or redo",
        ));
    };
    app.store.set_cursor(id, target).await?;
    s.cursor = target;
    Ok(Json(s.plan_state()?))
}

#[utoipa::path(post, path = "/api/v1/sessions/{id}/undo", tag = "plan", params(("id" = Uuid, Path, description = "session id")), request_body = BaseSeqRequest, responses((status = 200, body = PlanState), (status = 404, body = ApiErrorBody), (status = 409, body = ApiErrorBody), (status = 422, body = ApiErrorBody)))]
pub async fn undo(
    State(app): App,
    Path(id): Path<Uuid>,
    Json(r): Json<BaseSeqRequest>,
) -> ApiResult<Json<PlanState>> {
    move_cursor(&app, id, r.base_seq, false).await
}

#[utoipa::path(post, path = "/api/v1/sessions/{id}/redo", tag = "plan", params(("id" = Uuid, Path, description = "session id")), request_body = BaseSeqRequest, responses((status = 200, body = PlanState), (status = 404, body = ApiErrorBody), (status = 409, body = ApiErrorBody), (status = 422, body = ApiErrorBody)))]
pub async fn redo(
    State(app): App,
    Path(id): Path<Uuid>,
    Json(r): Json<BaseSeqRequest>,
) -> ApiResult<Json<PlanState>> {
    move_cursor(&app, id, r.base_seq, true).await
}

#[utoipa::path(post, path = "/api/v1/sessions/{id}/reset", tag = "plan", params(("id" = Uuid, Path, description = "session id")), request_body = BaseSeqRequest, responses((status = 200, body = PlanState), (status = 404, body = ApiErrorBody), (status = 409, body = ApiErrorBody), (status = 422, body = ApiErrorBody)))]
pub async fn reset(
    State(app): App,
    Path(id): Path<Uuid>,
    Json(r): Json<BaseSeqRequest>,
) -> ApiResult<Json<PlanState>> {
    let h = app.session(id).await?;
    let mut s = h.lock().await;
    s.check_base(r.base_seq)?;
    let base = s
        .entries
        .first()
        .cloned()
        .ok_or_else(|| ApiError::internal("no baseline"))?;
    app.commit(
        &mut s,
        EntryLabel::new("reset", &[]),
        "reset",
        base.problem_rev,
        base.plan,
        base.shift,
    )
    .await?;
    Ok(Json(s.plan_state()?))
}

#[utoipa::path(post, path = "/api/v1/sessions/{id}/freeze", tag = "shift", params(("id" = Uuid, Path, description = "session id")), request_body = FreezeRequest, responses((status = 200, body = PlanState), (status = 404, body = ApiErrorBody), (status = 409, body = ApiErrorBody), (status = 422, body = ApiErrorBody)))]
#[allow(clippy::many_single_char_names)] // h, s, p, r as in the other handlers
pub async fn freeze_handler(
    State(app): App,
    Path(id): Path<Uuid>,
    Json(r): Json<FreezeRequest>,
) -> ApiResult<Json<PlanState>> {
    let h = app.session(id).await?;
    let mut s = h.lock().await;
    s.check_base(r.base_seq)?;
    let cur = s.current()?.clone();
    let p = s.problem(cur.problem_rev)?;
    let (plan, shift) = freeze(&p, &cur.plan, &cur.shift, r.at, r.breakdown_vehicle_id.as_deref())?;
    let at = format!("{:02}:{:02}", r.at / 3600, r.at % 3600 / 60);
    let label = match &r.breakdown_vehicle_id {
        Some(v) => EntryLabel::new("freeze", &[("at", &at), ("vehicle", v)]),
        None => EntryLabel::new("freeze", &[("at", &at)]),
    };
    app.commit(&mut s, label, "freeze", cur.problem_rev, plan, shift)
        .await?;
    Ok(Json(s.plan_state()?))
}

#[utoipa::path(post, path = "/api/v1/sessions/{id}/inject", tag = "shift", params(("id" = Uuid, Path, description = "session id")), request_body = InjectRequest, responses((status = 200, body = SessionView), (status = 404, body = ApiErrorBody), (status = 409, body = ApiErrorBody), (status = 422, body = ApiErrorBody)))]
pub async fn inject(
    State(app): App,
    Path(id): Path<Uuid>,
    Json(r): Json<InjectRequest>,
) -> ApiResult<Json<SessionView>> {
    let h = app.session(id).await?;
    let mut s = h.lock().await;
    s.check_base(r.base_seq)?;
    let cur = s.current()?.clone();
    let p = s.problem(cur.problem_rev)?;
    let rush = p.jobs.iter().filter(|j| j.kind == JobKind::Rush).count();
    if rush >= MAX_INJECTED as usize {
        return Err(ApiError::unprocessable(
            "inject_limit",
            format!("at most {MAX_INJECTED} rush orders per session"),
        ));
    }
    let point = GeoPoint {
        lat: r.lat,
        lon: r.lon,
    };
    let router = app.router.clone();
    let (next, job_id) = inject_rush(
        &p,
        router.as_ref(),
        &app.districts,
        &r.preset,
        point,
        r.at,
        rush + 1,
    )
    .map_err(|e| match e {
        InjectError::UnknownPreset(_) => ApiError::unprocessable("invalid_preset", e.to_string()),
        InjectError::NotRoutable | InjectError::Routing(_) => {
            ApiError::unprocessable("not_routable", e.to_string())
        }
    })?;
    let rev = s.next_rev();
    app.store.put_problem_rev(id, rev, &next).await?;
    s.problems.insert(rev, Arc::new(next));
    let mut plan = cur.plan.clone();
    plan.unassigned.push(job_id.clone());
    app.commit(
        &mut s,
        EntryLabel::new("inject", &[("job", &job_id)]),
        "inject",
        rev,
        plan,
        cur.shift.clone(),
    )
    .await?;
    Ok(Json(app.view(&s)?))
}

#[utoipa::path(post, path = "/api/v1/sessions/{id}/geometries", tag = "map", params(("id" = Uuid, Path, description = "session id")), request_body = GeometryRequest, responses((status = 200, body = GeometryResponse), (status = 400, body = ApiErrorBody)))]
pub async fn geometries(
    State(app): App,
    Path(id): Path<Uuid>,
    Json(r): Json<GeometryRequest>,
) -> ApiResult<Response> {
    if r.legs.len() > crate::geometry::MAX_LEGS {
        return Err(ApiError::bad_request(format!(
            "at most {} legs per request",
            crate::geometry::MAX_LEGS
        )));
    }
    let h = app.session(id).await?;
    let p = {
        let s = h.lock().await;
        let rev = s.problems.keys().max().copied().unwrap_or(0);
        s.problem(rev)?
    };
    let app2 = app.clone();
    let geometries =
        tokio::task::spawn_blocking(move || app2.geometry.legs(app2.router.as_ref(), &p, &r.legs))
            .await
            .map_err(ApiError::internal)?;
    let mut resp = Json(GeometryResponse { geometries }).into_response();
    resp.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, max-age=86400"),
    );
    Ok(resp)
}

#[utoipa::path(post, path = "/api/v1/sessions/{id}/solve", tag = "solve", params(("id" = Uuid, Path, description = "session id")), request_body = SolveRequest, responses((status = 202, body = RunInfo), (status = 400, body = ApiErrorBody), (status = 409, body = ApiErrorBody), (status = 429, body = ApiErrorBody)))]
pub async fn solve(
    State(app): App,
    Path(id): Path<Uuid>,
    Json(r): Json<SolveRequest>,
) -> ApiResult<(StatusCode, Json<RunInfo>)> {
    if !TIME_LIMITS_MS.contains(&r.time_limit_ms) {
        return Err(ApiError::bad_request(format!(
            "time_limit_ms must be one of {TIME_LIMITS_MS:?}"
        )));
    }
    if app.runs.waiting() >= app.cfg.max_queue {
        return Err(ApiError::new(
            StatusCode::TOO_MANY_REQUESTS,
            "busy",
            "all solver slots are busy; try again soon",
        ));
    }
    let h = app.session(id).await?;
    let mut s = h.lock().await;
    s.check_base(r.base_seq)?;
    let cur = s.current()?.clone();
    let p = s.problem(cur.problem_rev)?;
    for vid in mode_vehicles(&r.mode) {
        if !p.vehicles.iter().any(|v| &v.id == vid) {
            return Err(ApiError::bad_request(format!("unknown vehicle {vid}")));
        }
    }
    if let SolveMode::Regional { vehicle_ids } = &r.mode
        && vehicle_ids.is_empty()
    {
        return Err(ApiError::bad_request("regional mode needs at least one vehicle"));
    }
    // Engine selection with capability negotiation (§5.4).
    let requested = r.solver.clone().unwrap_or_else(|| default_engine(&app, &r.mode));
    let engine = app
        .engine(&requested)
        .ok_or_else(|| ApiError::bad_request(format!("unknown engine {requested}")))?;
    let missing = engine.capabilities().missing_for(&r.mode, &cur.shift);
    let (engine, substituted_from) = if missing.is_empty() {
        (engine, None)
    } else {
        let fallback = app
            .engine("local-search")
            .ok_or_else(|| ApiError::internal("local-search missing"))?;
        (fallback, Some(requested))
    };
    let info = RunInfo {
        run_id: Uuid::new_v4(),
        solver: engine.name().to_owned(),
        substituted_from: substituted_from.clone(),
        mode: r.mode.clone(),
        time_limit_ms: r.time_limit_ms,
        queue_position: u32::try_from(app.runs.waiting()).unwrap_or(0),
    };
    app.store
        .insert_run(&RunRecord {
            id: info.run_id,
            session_id: id,
            solver: info.solver.clone(),
            substituted_from,
            mode: r.mode.clone(),
            time_limit_ms: r.time_limit_ms,
            initial_cost: cur.kpis.total_cost,
        })
        .await?;
    let handle = app.runs.register(info.clone(), id);
    s.active_run = Some(info.clone());
    let task = SolveTask {
        problem: p,
        current: cur.plan.clone(),
        shift: cur.shift.clone(),
        mode: r.mode.clone(),
        time_limit: Duration::from_millis(u64::from(r.time_limit_ms)),
        seed: None,
        max_iterations: None,
    };
    let job = RunJob {
        app: app.clone(),
        session: h.clone(),
        handle,
        engine,
        task,
        missing: if info.substituted_from.is_some() {
            missing
        } else {
            Vec::new()
        },
        base_seq: cur.seq,
        problem_rev: cur.problem_rev,
    };
    drop(s);
    tokio::spawn(execute(job));
    Ok((StatusCode::ACCEPTED, Json(info)))
}

fn mode_vehicles(mode: &SolveMode) -> &[String] {
    match mode {
        SolveMode::Regional { vehicle_ids }
        | SolveMode::Resequence {
            vehicle_ids: Some(vehicle_ids),
        } => vehicle_ids,
        _ => &[],
    }
}

/// `vrp-core` for global/regional when registered; `local-search` otherwise.
fn default_engine(app: &AppState, mode: &SolveMode) -> String {
    let prefer = match mode {
        SolveMode::Global | SolveMode::Regional { .. } => "vrp-core",
        SolveMode::Resequence { .. } => "local-search",
    };
    if app.engine(prefer).is_some() {
        prefer.to_owned()
    } else {
        "local-search".to_owned()
    }
}

#[utoipa::path(get, path = "/api/v1/sessions/{id}/runs/{run_id}/events", tag = "solve", params(("id" = Uuid, Path, description = "session id"), ("run_id" = Uuid, Path, description = "run id")), responses((status = 200, content_type = "text/event-stream", description = "SSE: queued, started, progress, incumbent, completed, failed")))]
pub async fn events(
    State(app): App,
    Path((id, run_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Sse<impl Stream<Item = Result<axum::response::sse::Event, Infallible>>>> {
    let handle = app
        .runs
        .get(run_id)
        .filter(|h| h.session_id == id)
        .ok_or_else(|| ApiError::not_found("run"))?;
    let stream = handle.subscribe().map(|i| Ok(i.to_event()));
    Ok(Sse::new(stream).keep_alive(
        KeepAlive::new()
            .interval(Duration::from_secs(15))
            .text("keep-alive"),
    ))
}

#[utoipa::path(post, path = "/api/v1/sessions/{id}/runs/{run_id}/cancel", tag = "solve", params(("id" = Uuid, Path, description = "session id"), ("run_id" = Uuid, Path, description = "run id")), responses((status = 202, description = "cancel requested")))]
pub async fn cancel(State(app): App, Path((id, run_id)): Path<(Uuid, Uuid)>) -> ApiResult<StatusCode> {
    let handle = app
        .runs
        .get(run_id)
        .filter(|h| h.session_id == id)
        .ok_or_else(|| ApiError::not_found("run"))?;
    handle.cancel.store(true, std::sync::atomic::Ordering::SeqCst);
    Ok(StatusCode::ACCEPTED)
}

pub async fn api_not_found() -> ApiError {
    ApiError::not_found("endpoint")
}

/// Shared header map helper for tests.
pub fn json_headers() -> HeaderMap {
    let mut h = HeaderMap::new();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static("application/json"));
    h
}

/// The `OpenAPI` 3.1 document of `/api/v1` (served at `/api/v1/openapi.json`).
#[derive(utoipa::OpenApi)]
#[openapi(
    info(
        title = "VIENNA DISPATCH API",
        version = "1.0.0",
        description = "Dispatch control room demo: sessions, edits, freeze, rush orders, solves with SSE."
    ),
    paths(
        health,
        scenarios,
        create_session,
        get_session,
        edit,
        undo,
        redo,
        reset,
        freeze_handler,
        inject,
        geometries,
        solve,
        events,
        cancel,
        openapi_json
    ),
    components(schemas(
        Health,
        About,
        crate::views::SolverInfo,
        SessionView,
        crate::views::ProblemView,
        PlanState,
        RunInfo,
        crate::views::Limits,
        CreateSessionRequest,
        EditRequest,
        BaseSeqRequest,
        FreezeRequest,
        InjectRequest,
        GeometryRequest,
        crate::views::LegKey,
        crate::views::LegGeometry,
        GeometryResponse,
        SolveRequest,
        ApiErrorBody,
        crate::views::ErrorBody,
        crate::views::QueuedEvent,
        crate::views::StartedEvent,
        crate::views::IncumbentEvent,
        crate::views::CompletedEvent
    ))
)]
#[derive(Debug)]
pub struct ApiDoc;

#[utoipa::path(get, path = "/api/v1/openapi.json", tag = "meta", responses((status = 200, description = "this document")))]
pub async fn openapi_json() -> Json<utoipa::openapi::OpenApi> {
    Json(<ApiDoc as utoipa::OpenApi>::openapi())
}
