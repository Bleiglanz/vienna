#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! Public-hosting guards (S20): rate limit, body limit, headers, sweeper, FIFO solve queue.

use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use vienna_routing::{Districts, HaversineRouter};
use vienna_server::config::Config;
use vienna_server::state::{AppState, Blobs};
use vienna_server::store::MemStore;
use vienna_server::{assemble, build_router, engines, spawn_sweeper};

fn state(cfg: Config) -> Arc<AppState> {
    assemble(
        cfg,
        Arc::new(HaversineRouter::new()),
        Districts::default(),
        Arc::new(MemStore::new()),
        Blobs::default(),
        engines(),
    )
    .unwrap()
}

async fn call(app: &Router, method: &str, path: &str, body: Option<Value>) -> (StatusCode, Value) {
    let mut req = Request::builder()
        .method(method)
        .uri(path)
        .header("x-forwarded-for", "203.0.113.7");
    let body = match body {
        Some(b) => {
            req = req.header(header::CONTENT_TYPE, "application/json");
            Body::from(b.to_string())
        }
        None => Body::empty(),
    };
    let resp = app.clone().oneshot(req.body(body).unwrap()).await.unwrap();
    let status = resp.status();
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

async fn new_session(app: &Router) -> (StatusCode, Value) {
    call(
        app,
        "POST",
        "/api/v1/sessions",
        Some(json!({ "scenario_id": "vienna-morning-wave" })),
    )
    .await
}

#[tokio::test]
async fn eleventh_session_within_a_minute_is_rate_limited() {
    let app = build_router(state(Config {
        trust_proxy: true,
        ..Config::default()
    }));
    for i in 0..10 {
        let (s, v) = new_session(&app).await;
        assert_eq!(s, StatusCode::OK, "session {i}: {v}");
    }
    let (s, v) = new_session(&app).await;
    assert_eq!(s, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(v["error"]["code"], "rate_limited");
}

#[tokio::test]
async fn max_sessions_is_enforced() {
    let app = build_router(state(Config {
        max_sessions: 2,
        ..Config::default()
    }));
    assert_eq!(new_session(&app).await.0, StatusCode::OK);
    assert_eq!(new_session(&app).await.0, StatusCode::OK);
    let (s, v) = new_session(&app).await;
    assert_eq!(s, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(v["error"]["code"], "busy");
}

#[tokio::test]
async fn oversized_body_is_refused() {
    let app = build_router(state(Config::default()));
    let (_, v) = new_session(&app).await;
    let id = v["session_id"].as_str().unwrap();
    let big = "x".repeat(70 * 1024);
    let req = Request::post(format!("/api/v1/sessions/{id}/geometries"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(format!("{{\"legs\": [], \"pad\": \"{big}\"}}")))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::PAYLOAD_TOO_LARGE);
}

#[tokio::test]
async fn security_headers_are_present() {
    let app = build_router(state(Config::default()));
    let resp = app
        .clone()
        .oneshot(Request::get("/api/v1/health").body(Body::empty()).unwrap())
        .await
        .unwrap();
    let h = resp.headers();
    assert_eq!(h["x-content-type-options"], "nosniff");
    assert_eq!(h["referrer-policy"], "no-referrer");
    let csp = h["content-security-policy"].to_str().unwrap();
    assert!(csp.contains("default-src 'self'"));
    assert!(csp.contains("worker-src 'self' blob:"));
    assert!(csp.contains("img-src 'self' data: blob:"));
    assert_eq!(h["x-robots-tag"], "noindex");
}

#[tokio::test]
async fn sweeper_deletes_idle_sessions_with_ttl_zero() {
    let st = state(Config {
        session_ttl: Duration::ZERO,
        sweep_interval: Duration::from_millis(50),
        ..Config::default()
    });
    let app = build_router(st.clone());
    let (_, v) = new_session(&app).await;
    let id = v["session_id"].as_str().unwrap().to_owned();
    spawn_sweeper(st);
    tokio::time::sleep(Duration::from_millis(300)).await;
    let (s, _) = call(&app, "GET", &format!("/api/v1/sessions/{id}"), None).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn one_slot_three_sessions_complete_in_order() {
    let app = build_router(state(Config {
        max_concurrent_solves: 1,
        ..Config::default()
    }));
    let mut runs = Vec::new();
    for _ in 0..3 {
        let (_, v) = new_session(&app).await;
        let id = v["session_id"].as_str().unwrap().to_owned();
        let (s, run) = call(
            &app,
            "POST",
            &format!("/api/v1/sessions/{id}/solve"),
            Some(json!({ "base_seq": 0, "mode": { "type": "global" }, "time_limit_ms": 2000, "solver": "local-search" })),
        )
        .await;
        assert_eq!(s, StatusCode::ACCEPTED);
        runs.push((id, run["run_id"].as_str().unwrap().to_owned()));
    }
    let mut finished = Vec::new();
    let mut handles = Vec::new();
    for (i, (id, run)) in runs.into_iter().enumerate() {
        let app = app.clone();
        handles.push(tokio::spawn(async move {
            let req = Request::get(format!("/api/v1/sessions/{id}/runs/{run}/events"))
                .body(Body::empty())
                .unwrap();
            let body = app
                .oneshot(req)
                .await
                .unwrap()
                .into_body()
                .collect()
                .await
                .unwrap()
                .to_bytes();
            let text = String::from_utf8_lossy(&body).into_owned();
            (i, std::time::Instant::now(), text)
        }));
    }
    for h in handles {
        finished.push(h.await.unwrap());
    }
    for (i, _, text) in &finished {
        assert!(text.contains("event: completed"), "run {i}: {text}");
        if *i > 0 {
            assert!(text.contains("event: queued"), "run {i} should have waited");
        }
    }
    finished.sort_by_key(|(_, t, _)| *t);
    let order: Vec<usize> = finished.iter().map(|(i, _, _)| *i).collect();
    assert_eq!(order, vec![0, 1, 2], "FIFO");
}
