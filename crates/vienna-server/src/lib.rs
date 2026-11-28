//! VIENNA DISPATCH server: axum app, stores, runs, SSE, tiles, guards.

pub mod api;
pub mod assets;
pub mod config;
pub mod error;
pub mod geometry;
pub mod guards;
pub mod runs;
pub mod state;
pub mod store;
pub mod views;

use std::sync::{Arc, Mutex};
use std::time::Instant;

use anyhow::Result;
use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::http::{HeaderName, HeaderValue};
use axum::routing::{get, post};
use tower_http::compression::CompressionLayer;
use tower_http::set_header::SetResponseHeaderLayer;
use vienna_routing::{ChRouter, Districts, HaversineRouter, Router as _};
use vrp_domain::{LocalSearchSolver, VrpSolver};

use crate::config::Config;
use crate::state::{AppState, Blobs};
use crate::store::{MemStore, PgStore, Store};

pub const BODY_LIMIT: usize = 64 * 1024;

pub const CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; \
img-src 'self' data: blob:; font-src 'self' data:; connect-src 'self'; worker-src 'self' blob:; \
child-src blob:; object-src 'none'; base-uri 'self'; frame-ancestors 'none'; form-action 'self'";

/// All engines this build offers, `local-search` first.
pub fn engines() -> Vec<Arc<dyn VrpSolver>> {
    engines_with_threads(2)
}

pub fn engines_with_threads(threads: usize) -> Vec<Arc<dyn VrpSolver>> {
    vec![
        Arc::new(LocalSearchSolver),
        Arc::new(vrp_engine_core::VrpCoreSolver {
            threads,
            mid_shift: true,
        }),
    ]
}

/// The `/api/v1` routes; the `OpenAPI` document must list exactly these paths (S21 test).
pub mod paths {
    pub const HEALTH: &str = "/api/v1/health";
    pub const SCENARIOS: &str = "/api/v1/scenarios";
    pub const SESSIONS: &str = "/api/v1/sessions";
    pub const SESSION: &str = "/api/v1/sessions/{id}";
    pub const EDIT: &str = "/api/v1/sessions/{id}/edit";
    pub const UNDO: &str = "/api/v1/sessions/{id}/undo";
    pub const REDO: &str = "/api/v1/sessions/{id}/redo";
    pub const RESET: &str = "/api/v1/sessions/{id}/reset";
    pub const FREEZE: &str = "/api/v1/sessions/{id}/freeze";
    pub const INJECT: &str = "/api/v1/sessions/{id}/inject";
    pub const GEOMETRIES: &str = "/api/v1/sessions/{id}/geometries";
    pub const SOLVE: &str = "/api/v1/sessions/{id}/solve";
    pub const EVENTS: &str = "/api/v1/sessions/{id}/runs/{run_id}/events";
    pub const CANCEL: &str = "/api/v1/sessions/{id}/runs/{run_id}/cancel";
    pub const OPENAPI: &str = "/api/v1/openapi.json";
    pub const ALL: [&str; 15] = [
        HEALTH, SCENARIOS, SESSIONS, SESSION, EDIT, UNDO, REDO, RESET, FREEZE, INJECT, GEOMETRIES, SOLVE,
        EVENTS, CANCEL, OPENAPI,
    ];
}

pub fn build_router(app: Arc<AppState>) -> Router {
    use paths as p;
    let api = Router::new()
        .route(p::HEALTH, get(api::health))
        .route(p::SCENARIOS, get(api::scenarios))
        .route(p::SESSIONS, post(api::create_session))
        .route(p::SESSION, get(api::get_session))
        .route(p::EDIT, post(api::edit))
        .route(p::UNDO, post(api::undo))
        .route(p::REDO, post(api::redo))
        .route(p::RESET, post(api::reset))
        .route(p::FREEZE, post(api::freeze_handler))
        .route(p::INJECT, post(api::inject))
        .route(p::GEOMETRIES, post(api::geometries))
        .route(p::SOLVE, post(api::solve))
        .route(p::EVENTS, get(api::events))
        .route(p::CANCEL, post(api::cancel))
        .route(p::OPENAPI, get(api::openapi_json))
        .route("/api/{*rest}", get(api::api_not_found).post(api::api_not_found))
        // gzip for JSON; the default predicate skips text/event-stream
        .layer(CompressionLayer::new().gzip(true));
    let tiles = Router::new()
        .route("/tiles/vienna.pmtiles", get(assets::pmtiles))
        .route("/tiles/glyphs/{fontstack}/{file}", get(assets::glyphs))
        .route("/tiles/sprites/{file}", get(assets::sprites))
        .route("/tiles/districts.geojson", get(assets::districts))
        .route("/robots.txt", get(assets::robots));
    Router::new()
        .merge(api)
        .merge(tiles)
        .fallback(get(assets::spa))
        .layer(DefaultBodyLimit::max(BODY_LIMIT))
        .layer(SetResponseHeaderLayer::overriding(
            HeaderName::from_static("x-content-type-options"),
            HeaderValue::from_static("nosniff"),
        ))
        .layer(SetResponseHeaderLayer::overriding(
            HeaderName::from_static("referrer-policy"),
            HeaderValue::from_static("no-referrer"),
        ))
        .layer(SetResponseHeaderLayer::if_not_present(
            HeaderName::from_static("content-security-policy"),
            HeaderValue::from_static(CSP),
        ))
        .layer(SetResponseHeaderLayer::if_not_present(
            HeaderName::from_static("x-robots-tag"),
            HeaderValue::from_static("noindex"),
        ))
        .with_state(app)
}

/// Assembles the state from explicit parts (tests use the haversine router + memory store).
pub fn assemble(
    cfg: Config,
    router: Arc<dyn vienna_routing::Router>,
    districts: Districts,
    store: Arc<dyn Store>,
    blobs: Blobs,
    engines: Vec<Arc<dyn VrpSolver>>,
) -> Result<Arc<AppState>> {
    let scenarios = vienna_scenarios::build_all(router.as_ref(), &districts)?;
    Ok(Arc::new(AppState {
        rate: guards::RateLimiter::new(cfg.rate_sessions_per_min),
        runs: runs::RunManager::new(cfg.max_concurrent_solves),
        cfg,
        router,
        districts,
        scenarios,
        store,
        sessions: Mutex::new(std::collections::HashMap::new()),
        seen: Mutex::new(std::collections::HashMap::new()),
        engines,
        blobs,
        geometry: geometry::GeometryCache::default(),
    }))
}

/// Production startup: router → scenarios → store → cleanup (§S5.3).
pub async fn startup(cfg: Config) -> Result<Arc<AppState>> {
    let t = Instant::now();
    let router: Arc<dyn vienna_routing::Router> = if let Some(b) = assets::baked("vienna_routing.bin.zst") {
        Arc::new(ChRouter::from_bytes(&b).map_err(|e| anyhow::anyhow!("{e}"))?)
    } else {
        tracing::warn!("no baked routing graph: using straight-line HaversineRouter (degraded)");
        Arc::new(HaversineRouter::new())
    };
    let routing_s = t.elapsed().as_secs_f64();
    let districts_geojson = assets::baked("districts.geojson");
    let districts = districts_geojson
        .as_ref()
        .and_then(|b| {
            std::str::from_utf8(b)
                .ok()
                .and_then(|t| Districts::from_geojson(t).ok())
        })
        .unwrap_or_default();
    let pmtiles = assets::baked("vienna.pmtiles");
    if pmtiles.is_none() {
        tracing::warn!("no baked basemap: /tiles/vienna.pmtiles answers 404");
    }
    let store: Arc<dyn Store> = match &cfg.database_url {
        Some(url) => Arc::new(PgStore::connect(url).await?),
        None => Arc::new(MemStore::new()),
    };
    let t2 = Instant::now();
    let threads = cfg.solver_threads;
    let app = assemble(
        cfg,
        router,
        districts,
        store,
        Blobs {
            pmtiles,
            districts_geojson,
        },
        engines_with_threads(threads),
    )?;
    let scenarios_s = t2.elapsed().as_secs_f64();
    let removed = app.store.delete_other_graph_versions(app.graph_version()).await?;
    let names: Vec<&str> = app.engines.iter().map(|e| e.name()).collect();
    tracing::info!(
        graph_version = app.graph_version(),
        store = app.store.kind(),
        engines = ?names,
        routing_load_s = routing_s,
        scenarios_s,
        removed_stale_sessions = removed,
        "VIENNA DISPATCH ready in {:.2}s",
        t.elapsed().as_secs_f64()
    );
    Ok(app)
}

/// Deletes idle sessions every `sweep_interval`.
pub fn spawn_sweeper(app: Arc<AppState>) {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(app.cfg.sweep_interval);
        loop {
            tick.tick().await;
            match app.store.delete_expired(app.cfg.session_ttl).await {
                Ok(n) if n > 0 => tracing::info!("sweeper removed {n} idle sessions"),
                Ok(_) => {}
                Err(e) => tracing::warn!("sweeper: {e}"),
            }
            app.evict_idle(app.cfg.session_ttl);
        }
    });
}

/// Keeps `HaversineRouter` reachable for callers that only import this crate.
pub fn haversine() -> Arc<dyn vienna_routing::Router> {
    let r = HaversineRouter::new();
    let _ = r.graph_version();
    Arc::new(r)
}
