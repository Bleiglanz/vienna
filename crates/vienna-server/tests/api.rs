#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![allow(clippy::assert_is_empty)] // plain asserts read better in tests
#![allow(clippy::many_single_char_names)] // short request helpers keep the tests readable
//! API integration tests through `tower::ServiceExt::oneshot` (S5.9).

use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use vienna_routing::{Districts, HaversineRouter};
use vienna_server::config::Config;
use vienna_server::state::Blobs;
use vienna_server::store::MemStore;
use vienna_server::{assemble, build_router, engines};
use vrp_domain::{
    LocalSearchSolver, SolveError, SolveObserver, SolveOutcome, SolveTask, SolverCapabilities, VrpSolver,
};

/// An engine without re-sequencing, to exercise capability substitution.
#[derive(Debug)]
struct NoReseq;

impl VrpSolver for NoReseq {
    fn name(&self) -> &'static str {
        "no-reseq"
    }
    fn capabilities(&self) -> SolverCapabilities {
        SolverCapabilities {
            resequence: false,
            ..SolverCapabilities::ALL
        }
    }
    fn solve(&self, task: &SolveTask, observer: &dyn SolveObserver) -> Result<SolveOutcome, SolveError> {
        LocalSearchSolver.solve(task, observer)
    }
}

fn app_with(slots: usize) -> Router {
    let cfg = Config {
        max_concurrent_solves: slots,
        ..Config::default()
    };
    let mut eng = engines();
    eng.push(Arc::new(NoReseq));
    let blobs = Blobs {
        pmtiles: Some(bytes::Bytes::from((0u8..=255).collect::<Vec<u8>>())),
        districts_geojson: None,
    };
    let state = assemble(
        cfg,
        Arc::new(HaversineRouter::new()),
        Districts::default(),
        Arc::new(MemStore::new()),
        blobs,
        eng,
    )
    .unwrap();
    build_router(state)
}

async fn call(app: &Router, method: &str, path: &str, body: Option<Value>) -> (StatusCode, Value) {
    let mut req = Request::builder().method(method).uri(path);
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
    let v = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, v)
}

async fn raw(app: &Router, req: Request<Body>) -> (StatusCode, axum::http::HeaderMap, bytes::Bytes) {
    let resp = app.clone().oneshot(req).await.unwrap();
    let (parts, body) = resp.into_parts();
    (
        parts.status,
        parts.headers,
        body.collect().await.unwrap().to_bytes(),
    )
}

async fn session(app: &Router) -> (String, Value) {
    let (s, v) = call(
        app,
        "POST",
        "/api/v1/sessions",
        Some(json!({ "scenario_id": "vienna-morning-wave" })),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    (v["session_id"].as_str().unwrap().to_owned(), v)
}

fn seq(v: &Value) -> u64 {
    v["seq"].as_u64().or_else(|| v["state"]["seq"].as_u64()).unwrap()
}

async fn edit(app: &Router, id: &str, base: u64, op: Value) -> (StatusCode, Value) {
    call(
        app,
        "POST",
        &format!("/api/v1/sessions/{id}/edit"),
        Some(json!({ "base_seq": base, "op": op })),
    )
    .await
}

fn mv(from_v: Option<&str>, from_i: u32, to_v: Option<&str>, to_i: u32, new_trip: bool) -> Value {
    json!({ "op": "move_item", "from": { "vehicle_id": from_v, "index": from_i },
            "to_vehicle_id": to_v, "to_index": to_i, "to_new_trip": new_trip })
}

/// Reads an SSE body to its end; returns `(event, data)` pairs.
async fn sse(app: &Router, id: &str, run: &str) -> Vec<(String, Value)> {
    let req = Request::get(format!("/api/v1/sessions/{id}/runs/{run}/events"))
        .body(Body::empty())
        .unwrap();
    let (s, h, body) = raw(app, req).await;
    assert_eq!(s, StatusCode::OK);
    assert!(
        h.get(header::CONTENT_ENCODING).is_none(),
        "SSE must not be compressed"
    );
    let text = String::from_utf8(body.to_vec()).unwrap();
    let mut out = Vec::new();
    for block in text.split("\n\n") {
        let mut ev = None;
        let mut data = String::new();
        for line in block.lines() {
            if let Some(e) = line.strip_prefix("event: ") {
                ev = Some(e.to_owned());
            } else if let Some(d) = line.strip_prefix("data: ") {
                data.push_str(d);
            }
        }
        if let Some(e) = ev {
            out.push((e, serde_json::from_str(&data).unwrap_or(Value::Null)));
        }
    }
    out
}

async fn solve(app: &Router, id: &str, base: u64, mode: Value, solver: Option<&str>) -> (StatusCode, Value) {
    call(
        app,
        "POST",
        &format!("/api/v1/sessions/{id}/solve"),
        Some(json!({ "base_seq": base, "mode": mode, "time_limit_ms": 2000, "solver": solver })),
    )
    .await
}

#[tokio::test]
async fn health_and_scenarios() {
    let app = app_with(2);
    let (s, h) = call(&app, "GET", "/api/v1/health", None).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(h["graph_version"], "haversine");
    assert_eq!(h["store"], "memory");
    let (_, sc) = call(&app, "GET", "/api/v1/scenarios", None).await;
    assert_eq!(sc.as_array().unwrap().len(), 3);
}

#[tokio::test]
async fn create_and_get_session() {
    let app = app_with(2);
    let (id, v) = session(&app).await;
    assert_eq!(v["problem"]["jobs"].as_array().unwrap().len(), 36);
    assert_eq!(v["state"]["seq"], 0);
    assert!(v["problem"].get("matrix").is_none());
    let (s, g) = call(&app, "GET", &format!("/api/v1/sessions/{id}"), None).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(g["session_id"], v["session_id"]);
    let (s, _) = call(
        &app,
        "GET",
        "/api/v1/sessions/00000000-0000-4000-8000-000000000000",
        None,
    )
    .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn every_edit_op() {
    let app = app_with(2);
    let (id, v) = session(&app).await;
    let mut base = seq(&v);
    let (s, st) = edit(&app, &id, base, mv(Some("T1"), 0, Some("T2"), 1, false)).await;
    assert_eq!(s, StatusCode::OK, "{st}");
    base = seq(&st);
    let (s, st) = edit(&app, &id, base, mv(Some("V1"), 0, Some("V2"), 0, true)).await;
    assert_eq!(s, StatusCode::OK, "{st}");
    let v2 = &st["plan"]["routes"][4]["items"];
    assert!(
        v2.as_array().unwrap().iter().any(|i| i["type"] == "reload"),
        "new trip adds a reload"
    );
    base = seq(&st);
    let (s, st) = edit(&app, &id, base, mv(Some("T2"), 0, None, 0, false)).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(st["plan"]["unassigned"].as_array().unwrap().len(), 1);
    base = seq(&st);
    let (s, st) = edit(&app, &id, base, mv(None, 0, Some("T2"), 0, false)).await;
    assert_eq!(s, StatusCode::OK);
    base = seq(&st);
    let (s, st) = edit(
        &app,
        &id,
        base,
        json!({ "op": "insert_break", "vehicle_id": "T3", "index": 1 }),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    base = seq(&st);
    let (s, st) = edit(
        &app,
        &id,
        base,
        json!({ "op": "remove_item", "vehicle_id": "T3", "index": 1 }),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{st}");
    base = seq(&st);
    let (s, st) = edit(
        &app,
        &id,
        base,
        json!({ "op": "insert_reload", "vehicle_id": "T3", "index": 2 }),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    base = seq(&st);
    let (s, st) = edit(
        &app,
        &id,
        base,
        json!({ "op": "auto_breaks", "vehicle_id": "T3" }),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    base = seq(&st);
    let job = st["plan"]["routes"][0]["items"][0]["job_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let (s, st) = edit(&app, &id, base, json!({ "op": "pin", "job_id": job })).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(st["shift"]["pinned"][&job], "T1");
    base = seq(&st);
    let (s, st) = edit(&app, &id, base, json!({ "op": "unpin", "job_id": job })).await;
    assert_eq!(s, StatusCode::OK);
    assert!(st["shift"]["pinned"].as_object().unwrap().is_empty());
}

#[tokio::test]
async fn stale_base_seq_conflicts() {
    let app = app_with(2);
    let (id, v) = session(&app).await;
    let (s, _) = edit(&app, &id, seq(&v), mv(Some("T1"), 0, Some("T1"), 1, false)).await;
    assert_eq!(s, StatusCode::OK);
    let (s, e) = edit(&app, &id, 0, mv(Some("T1"), 0, Some("T1"), 1, false)).await;
    assert_eq!(s, StatusCode::CONFLICT);
    assert_eq!(e["error"]["code"], "stale_state");
}

#[tokio::test]
async fn break_to_other_vehicle_and_pinned_move_are_refused() {
    let app = app_with(2);
    let (id, v) = session(&app).await;
    let (_, st) = edit(
        &app,
        &id,
        seq(&v),
        json!({ "op": "insert_break", "vehicle_id": "T1", "index": 1 }),
    )
    .await;
    let (s, e) = edit(&app, &id, seq(&st), mv(Some("T1"), 1, Some("T2"), 0, false)).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(e["error"]["code"], "invalid_edit");
    let job = st["plan"]["routes"][0]["items"][0]["job_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let (_, st) = edit(&app, &id, seq(&st), json!({ "op": "pin", "job_id": job })).await;
    let (s, e) = edit(&app, &id, seq(&st), mv(Some("T1"), 0, Some("T2"), 0, false)).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(e["error"]["code"], "constraint_violated");
    assert_eq!(e["error"]["detail"]["rule"], "K5");
}

#[tokio::test]
async fn undo_redo_reset_with_truncation() {
    let app = app_with(2);
    let (id, v) = session(&app).await;
    let base_cost = v["state"]["evaluated"]["kpis"]["total_cost"].as_f64().unwrap();
    let (_, a) = edit(&app, &id, 0, mv(Some("T1"), 0, Some("T2"), 0, false)).await;
    let (_, b) = edit(&app, &id, seq(&a), mv(Some("T3"), 0, Some("T2"), 0, false)).await;
    let path = |op: &str| format!("/api/v1/sessions/{id}/{op}");
    let (s, u) = call(&app, "POST", &path("undo"), Some(json!({ "base_seq": seq(&b) }))).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(seq(&u), seq(&a));
    assert_eq!(u["can_redo"], true);
    let (_, r) = call(&app, "POST", &path("redo"), Some(json!({ "base_seq": seq(&u) }))).await;
    assert_eq!(seq(&r), seq(&b));
    assert_eq!(r["can_redo"], false);
    // undo, then a new edit truncates the redo branch
    let (_, u) = call(&app, "POST", &path("undo"), Some(json!({ "base_seq": seq(&r) }))).await;
    let (_, c) = edit(&app, &id, seq(&u), mv(Some("V1"), 0, Some("V2"), 0, false)).await;
    assert_eq!(c["can_redo"], false);
    let (s, _) = call(&app, "POST", &path("redo"), Some(json!({ "base_seq": seq(&c) }))).await;
    assert_eq!(s, StatusCode::CONFLICT);
    let (_, z) = call(&app, "POST", &path("reset"), Some(json!({ "base_seq": seq(&c) }))).await;
    assert_eq!(z["label"]["key"], "reset");
    let cost = z["evaluated"]["kpis"]["total_cost"].as_f64().unwrap();
    assert!((cost - base_cost).abs() < 1e-6);
    assert_eq!(z["can_undo"], true);
}

#[tokio::test]
async fn global_solve_streams_events() {
    let app = app_with(2);
    let (id, v) = session(&app).await;
    let (s, run) = solve(&app, &id, seq(&v), json!({ "type": "global" }), None).await;
    assert_eq!(s, StatusCode::ACCEPTED, "{run}");
    // edits are refused while solving
    let (s, e) = edit(&app, &id, seq(&v), mv(Some("T1"), 0, Some("T1"), 1, false)).await;
    assert_eq!(s, StatusCode::CONFLICT);
    assert_eq!(e["error"]["code"], "solve_in_progress");
    let ev = sse(&app, &id, run["run_id"].as_str().unwrap()).await;
    let names: Vec<&str> = ev.iter().map(|(e, _)| e.as_str()).collect();
    assert!(names.contains(&"started"), "{names:?}");
    assert!(
        names.iter().filter(|n| **n == "progress").count() >= 1,
        "{names:?}"
    );
    assert!(
        names.iter().filter(|n| **n == "incumbent").count() >= 1,
        "{names:?}"
    );
    assert_eq!(names.iter().filter(|n| **n == "completed").count(), 1);
    let done = &ev.iter().find(|(e, _)| e == "completed").unwrap().1;
    assert_eq!(done["applied"], true);
    assert_eq!(done["state"]["evaluated"]["kpis"]["violation_count"], 0);
    // replay after completion
    let again = sse(&app, &id, run["run_id"].as_str().unwrap()).await;
    assert_eq!(again.last().unwrap().0, "completed");
}

#[tokio::test]
async fn regional_and_substitution() {
    let app = app_with(2);
    let (id, v) = session(&app).await;
    let before = v["state"]["plan"]["routes"].clone();
    let (s, run) = solve(
        &app,
        &id,
        seq(&v),
        json!({ "type": "regional", "vehicle_ids": ["T1", "V1"] }),
        None,
    )
    .await;
    assert_eq!(s, StatusCode::ACCEPTED);
    let ev = sse(&app, &id, run["run_id"].as_str().unwrap()).await;
    let done = &ev.last().unwrap().1;
    for (i, r) in done["state"]["plan"]["routes"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
    {
        if r["vehicle_id"] != "T1" && r["vehicle_id"] != "V1" {
            assert_eq!(r, &before[i]);
        }
    }
    let base = done["state"]["seq"].as_u64().unwrap();
    let (s, run) = solve(
        &app,
        &id,
        base,
        json!({ "type": "resequence", "vehicle_ids": null }),
        Some("no-reseq"),
    )
    .await;
    assert_eq!(s, StatusCode::ACCEPTED);
    assert_eq!(run["solver"], "local-search");
    assert_eq!(run["substituted_from"], "no-reseq");
    let ev = sse(&app, &id, run["run_id"].as_str().unwrap()).await;
    let started = &ev.iter().find(|(e, _)| e == "started").unwrap().1;
    assert_eq!(started["missing"][0], "resequence");
}

#[tokio::test]
async fn cancel_finishes_with_best_so_far() {
    let app = app_with(2);
    let (id, v) = session(&app).await;
    let (_, run) = call(
        &app,
        "POST",
        &format!("/api/v1/sessions/{id}/solve"),
        Some(json!({ "base_seq": seq(&v), "mode": { "type": "global" }, "time_limit_ms": 30000 })),
    )
    .await;
    let run_id = run["run_id"].as_str().unwrap().to_owned();
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    let t = std::time::Instant::now();
    let (s, _) = call(
        &app,
        "POST",
        &format!("/api/v1/sessions/{id}/runs/{run_id}/cancel"),
        None,
    )
    .await;
    assert_eq!(s, StatusCode::ACCEPTED);
    let ev = sse(&app, &id, &run_id).await;
    assert!(t.elapsed().as_millis() < 1500, "cancel took {:?}", t.elapsed());
    assert_eq!(ev.last().unwrap().0, "completed");
}

#[tokio::test]
async fn queue_reports_position_with_one_slot() {
    let app = app_with(1);
    let (a, va) = session(&app).await;
    let (b, vb) = session(&app).await;
    let (_, ra) = solve(&app, &a, seq(&va), json!({ "type": "global" }), None).await;
    let (_, rb) = solve(&app, &b, seq(&vb), json!({ "type": "global" }), None).await;
    let eb = sse(&app, &b, rb["run_id"].as_str().unwrap()).await;
    assert_eq!(
        eb[0].0,
        "queued",
        "{:?}",
        eb.iter().map(|e| &e.0).collect::<Vec<_>>()
    );
    assert_eq!(eb[0].1["position"], 1);
    let ea = sse(&app, &a, ra["run_id"].as_str().unwrap()).await;
    assert_eq!(ea.last().unwrap().0, "completed");
}

#[tokio::test]
async fn bad_time_limit_rejected() {
    let app = app_with(1);
    let (id, v) = session(&app).await;
    let (s, _) = call(
        &app,
        "POST",
        &format!("/api/v1/sessions/{id}/solve"),
        Some(json!({ "base_seq": seq(&v), "mode": { "type": "global" }, "time_limit_ms": 1234 })),
    )
    .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn geometries_endpoint() {
    let app = app_with(1);
    let (id, _) = session(&app).await;
    let req = Request::post(format!("/api/v1/sessions/{id}/geometries"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            json!({ "legs": [{ "profile": "van", "from": 0, "to": 5 }] }).to_string(),
        ))
        .unwrap();
    let (s, h, body) = raw(&app, req).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(h[header::CACHE_CONTROL], "private, max-age=86400");
    let v: Value = serde_json::from_slice(&body).unwrap();
    assert!(v["geometries"][0]["coords"].as_array().unwrap().len() >= 2);
}

#[tokio::test]
async fn pmtiles_range_requests() {
    let app = app_with(1);
    let get = |r: Option<&str>| {
        let mut b = Request::get("/tiles/vienna.pmtiles");
        if let Some(r) = r {
            b = b.header(header::RANGE, r);
        }
        b.body(Body::empty()).unwrap()
    };
    let (s, h, body) = raw(&app, get(Some("bytes=0-9"))).await;
    assert_eq!(s, StatusCode::PARTIAL_CONTENT);
    assert_eq!(h[header::CONTENT_RANGE], "bytes 0-9/256");
    assert_eq!(body.len(), 10);
    assert!(h.get(header::CONTENT_ENCODING).is_none());
    let (_, h, body) = raw(&app, get(Some("bytes=-6"))).await;
    assert_eq!(h[header::CONTENT_RANGE], "bytes 250-255/256");
    assert_eq!(body.len(), 6);
    let (_, _, body) = raw(&app, get(Some("bytes=250-"))).await;
    assert_eq!(body.len(), 6);
    let (s, h, _) = raw(&app, get(Some("bytes=999-"))).await;
    assert_eq!(s, StatusCode::RANGE_NOT_SATISFIABLE);
    assert_eq!(h[header::CONTENT_RANGE], "bytes */256");
    let (s, _, body) = raw(&app, get(None)).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(body.len(), 256);
    let head = Request::head("/tiles/vienna.pmtiles")
        .body(Body::empty())
        .unwrap();
    let (s, h, _) = raw(&app, head).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(h[header::ACCEPT_RANGES], "bytes");
}

#[tokio::test]
async fn glyph_fallback_static_and_spa() {
    let app = app_with(1);
    let baked = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../baked/glyphs/Noto Sans Regular"
    ));
    if baked.exists() {
        let ok = Request::get("/tiles/glyphs/Noto%20Sans%20Regular/0-255.pbf")
            .body(Body::empty())
            .unwrap();
        let (s, _, body) = raw(&app, ok).await;
        assert_eq!(s, StatusCode::OK);
        assert!(!body.is_empty());
        let missing = Request::get("/tiles/glyphs/Noto%20Sans%20Regular/70144-70399.pbf")
            .body(Body::empty())
            .unwrap();
        let (s, _, body) = raw(&app, missing).await;
        assert_eq!(s, StatusCode::OK);
        assert!(body.is_empty());
    } else {
        println!("SKIPPED glyph assertions: no baked glyphs");
    }
    let (s, h, body) = raw(&app, Request::get("/robots.txt").body(Body::empty()).unwrap()).await;
    assert_eq!(s, StatusCode::OK);
    assert!(String::from_utf8_lossy(&body).contains("Disallow: /"));
    assert_eq!(h["x-content-type-options"], "nosniff");
    assert_eq!(h["referrer-policy"], "no-referrer");
    assert!(h.contains_key("content-security-policy"));
    let dist = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../frontend/dist/index.html"
    ));
    let (s, h, body) = raw(
        &app,
        Request::get("/some/client/route").body(Body::empty()).unwrap(),
    )
    .await;
    if dist.exists() {
        assert_eq!(s, StatusCode::OK);
        assert!(h[header::CONTENT_TYPE].to_str().unwrap().starts_with("text/html"));
        assert!(String::from_utf8_lossy(&body).contains("<div id=\"root\">"));
    }
    let (s, v) = call(&app, "GET", "/api/v1/nope", None).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    assert_eq!(v["error"]["code"], "not_found");
}

#[tokio::test]
async fn api_json_is_gzipped_when_asked() {
    let app = app_with(1);
    let req = Request::get("/api/v1/scenarios")
        .header(header::ACCEPT_ENCODING, "gzip")
        .body(Body::empty())
        .unwrap();
    let (s, h, _) = raw(&app, req).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(h[header::CONTENT_ENCODING], "gzip");
    let req = Request::get("/tiles/vienna.pmtiles")
        .header(header::ACCEPT_ENCODING, "gzip")
        .body(Body::empty())
        .unwrap();
    let (_, h, _) = raw(&app, req).await;
    assert!(h.get(header::CONTENT_ENCODING).is_none());
}
