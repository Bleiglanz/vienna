#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![allow(clippy::assert_is_empty)] // plain asserts read better in tests
#![allow(clippy::many_single_char_names)] // short request helpers keep the tests readable
//! S12 (freeze, breakdown, K1–K5 through the API) and S13 (rush orders).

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

fn districts() -> Districts {
    std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../baked/districts.geojson"
    ))
    .ok()
    .and_then(|t| Districts::from_geojson(&t).ok())
    .unwrap_or_default()
}

fn app() -> Router {
    let state = assemble(
        Config::default(),
        Arc::new(HaversineRouter::new()),
        districts(),
        Arc::new(MemStore::new()),
        Blobs::default(),
        engines(),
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
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

fn seq(v: &Value) -> u64 {
    v["seq"].as_u64().or_else(|| v["state"]["seq"].as_u64()).unwrap()
}

fn mv(from_v: Option<&str>, from_i: u64, to_v: Option<&str>, to_i: u64, new_trip: bool) -> Value {
    json!({ "op": "move_item", "from": { "vehicle_id": from_v, "index": from_i },
            "to_vehicle_id": to_v, "to_index": to_i, "to_new_trip": new_trip })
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

fn prefix_len(st: &Value, v: &str) -> u64 {
    st["shift"]["locked"][v].as_array().map_or(0, |a| a.len() as u64)
}

fn route<'a>(st: &'a Value, v: &str) -> &'a Vec<Value> {
    st["plan"]["routes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["vehicle_id"] == v)
        .unwrap()["items"]
        .as_array()
        .unwrap()
}

/// Session frozen at 07:00 with a breakdown of T1.
async fn frozen(app: &Router) -> (String, Value, Value) {
    let (_, s) = call(
        app,
        "POST",
        "/api/v1/sessions",
        Some(json!({ "scenario_id": "vienna-morning-wave" })),
    )
    .await;
    let id = s["session_id"].as_str().unwrap().to_owned();
    let before = s["state"].clone();
    let (st, f) = call(
        app,
        "POST",
        &format!("/api/v1/sessions/{id}/freeze"),
        Some(json!({ "base_seq": seq(&s), "at": 25200, "breakdown_vehicle_id": "T1" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{f}");
    (id, before, f)
}

#[tokio::test]
async fn freeze_with_breakdown_locks_and_unassigns() {
    let app = app();
    let (_, before, f) = frozen(&app).await;
    assert_eq!(f["shift"]["frozen_at"], 25200);
    assert_eq!(f["shift"]["disabled"]["T1"], 25200);
    assert_eq!(f["label"]["key"], "freeze");
    assert_eq!(f["label"]["args"]["vehicle"], "T1");
    // T1's route equals its prefix; its remaining stops are unassigned
    let t1 = route(&f, "T1");
    assert_eq!(t1.len() as u64, prefix_len(&f, "T1"));
    let before_t1: Vec<&str> = route(&before, "T1")
        .iter()
        .filter_map(|i| i["job_id"].as_str())
        .collect();
    let un: Vec<&str> = f["plan"]["unassigned"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert!(!un.is_empty());
    for j in &un {
        assert!(before_t1.contains(j), "{j} was not on T1");
    }
    assert!(f["evaluated"]["routes"][0]["disabled_at"].is_number());
}

#[tokio::test]
async fn frozen_constraints_are_enforced() {
    let app = app();
    let (id, _, f) = frozen(&app).await;
    // K1: a locked stop cannot move
    let (s, e) = edit(&app, &id, seq(&f), mv(Some("T2"), 0, Some("T3"), 0, false)).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(e["error"]["detail"]["rule"], "K1");
    // K3: an on-board delivery cannot change vehicle
    let onboard = f["shift"]["onboard"].as_object().unwrap();
    let (job, veh) = onboard.iter().next().expect("some goods on board at 07:00");
    let veh = veh.as_str().unwrap();
    let idx = route(&f, veh)
        .iter()
        .position(|i| i["job_id"] == job.as_str())
        .unwrap() as u64;
    let other = if veh == "T2" { "T3" } else { "T2" };
    let (s, e) = edit(&app, &id, seq(&f), mv(Some(veh), idx, Some(other), 99, false)).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{e}");
    assert_eq!(e["error"]["detail"]["rule"], "K3");
    // K4: a fresh delivery cannot join an on-road vehicle's current trip …
    let plen = prefix_len(&f, veh);
    let (s, e) = edit(&app, &id, seq(&f), mv(None, 0, Some(veh), plen, false)).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{e}");
    assert_eq!(e["error"]["detail"]["rule"], "K4");
    // … but it may go on a new trip from the depot
    let (s, st) = edit(&app, &id, seq(&f), mv(None, 0, Some(veh), 0, true)).await;
    assert_eq!(s, StatusCode::OK, "{st}");
    // freezing earlier than the current freeze → 422
    let (s, e) = call(
        &app,
        "POST",
        &format!("/api/v1/sessions/{id}/freeze"),
        Some(json!({ "base_seq": seq(&st), "at": 24000 })),
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(e["error"]["code"], "invalid_freeze");
    // undo twice: back to the unfrozen entry
    let (_, u) = call(
        &app,
        "POST",
        &format!("/api/v1/sessions/{id}/undo"),
        Some(json!({ "base_seq": seq(&st) })),
    )
    .await;
    let (_, u) = call(
        &app,
        "POST",
        &format!("/api/v1/sessions/{id}/undo"),
        Some(json!({ "base_seq": seq(&u) })),
    )
    .await;
    assert!(u["shift"]["frozen_at"].is_null());
}

#[tokio::test]
async fn pure_pickup_may_join_current_trip() {
    let app = app();
    let (id, _, f) = frozen(&app).await;
    let (s, v) = call(
        &app,
        "POST",
        &format!("/api/v1/sessions/{id}/inject"),
        Some(json!({ "base_seq": seq(&f), "preset": "cafe_empties", "lat": 48.2033, "lon": 16.3585, "at": 25200 })),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let un = v["state"]["plan"]["unassigned"].as_array().unwrap();
    let idx = un.iter().position(|j| j == "R01").unwrap() as u64;
    let veh = f["shift"]["onboard"]
        .as_object()
        .unwrap()
        .values()
        .next()
        .unwrap()
        .as_str()
        .unwrap()
        .to_owned();
    let plen = prefix_len(&v["state"], &veh);
    let (s, st) = edit(&app, &id, seq(&v), mv(None, idx, Some(&veh), plen, false)).await;
    assert_eq!(s, StatusCode::OK, "{st}");
    let r = st["evaluated"]["routes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["vehicle_id"] == veh.as_str())
        .unwrap();
    let act = r["activities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["kind"]["job_id"] == "R01")
        .unwrap();
    assert!(act["load_after"]["crates"].is_number(), "capacity is evaluated");
}

#[tokio::test]
async fn rush_orders() {
    let app = app();
    let (_, s) = call(
        &app,
        "POST",
        "/api/v1/sessions",
        Some(json!({ "scenario_id": "vienna-morning-wave" })),
    )
    .await;
    let id = s["session_id"].as_str().unwrap().to_owned();
    let n0 = s["problem"]["locations"].as_array().unwrap().len();
    let inject = |base: u64, lat: f64, lon: f64| {
        let app = app.clone();
        let id = id.clone();
        async move {
            call(
                &app,
                "POST",
                &format!("/api/v1/sessions/{id}/inject"),
                Some(
                    json!({ "base_seq": base, "preset": "keg_return", "lat": lat, "lon": lon, "at": 30000 }),
                ),
            )
            .await
        }
    };
    let (st, v) = inject(seq(&s), 48.2290, 16.4120).await;
    assert_eq!(st, StatusCode::OK, "{v}");
    let job = v["problem"]["jobs"]
        .as_array()
        .unwrap()
        .iter()
        .find(|j| j["id"] == "R01")
        .unwrap()
        .clone();
    assert_eq!(job["origin"]["type"], "rush");
    assert_eq!(job["delivery"]["crates"], 0);
    assert_eq!(job["time_window"]["start"], 30000);
    assert_eq!(job["time_window"]["end"], 30000 + 3 * 3600);
    if !districts().is_empty() {
        assert_eq!(job["district"], 22, "Donaustadt");
    }
    assert!(
        v["state"]["plan"]["unassigned"]
            .as_array()
            .unwrap()
            .contains(&json!("R01"))
    );
    assert_eq!(v["problem"]["locations"].as_array().unwrap().len(), n0 + 1);
    assert_eq!(v["state"]["problem_rev"], 1);
    // outside the bbox → not routable
    let (st, e) = inject(seq(&v), 47.0, 15.0).await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(e["error"]["code"], "not_routable");
    // undo → previous revision, job gone; redo → back
    let (_, u) = call(
        &app,
        "POST",
        &format!("/api/v1/sessions/{id}/undo"),
        Some(json!({ "base_seq": seq(&v) })),
    )
    .await;
    assert_eq!(u["problem_rev"], 0);
    assert!(
        !u["plan"]["unassigned"]
            .as_array()
            .unwrap()
            .contains(&json!("R01"))
    );
    let (_, r) = call(
        &app,
        "POST",
        &format!("/api/v1/sessions/{id}/redo"),
        Some(json!({ "base_seq": seq(&u) })),
    )
    .await;
    assert_eq!(r["problem_rev"], 1);
    // limit: 12 rush orders, the 13th is refused
    let mut base = seq(&r);
    for k in 0..11 {
        let (st, v) = inject(base, 48.20 + 0.003 * f64::from(k), 16.37).await;
        assert_eq!(st, StatusCode::OK, "{v}");
        base = seq(&v);
    }
    let (st, e) = inject(base, 48.19, 16.36).await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(e["error"]["code"], "inject_limit");
}

#[tokio::test]
async fn injected_matrix_is_square_and_finite() {
    use vienna_routing::Router as _;
    let router = HaversineRouter::new();
    let s = vienna_scenarios::morning_wave(&router).unwrap();
    let (p, id) = vienna_scenarios::inject_rush(
        &s.problem,
        &router,
        &Districts::default(),
        "pallet_return",
        vrp_domain::GeoPoint {
            lat: 48.1920,
            lon: 16.4150,
        },
        33300,
        1,
    )
    .unwrap();
    let n = p.locations.len();
    assert_eq!(id, "R01");
    for prof in vrp_domain::Profile::ALL {
        let m = p.matrix.durations_s.get(prof);
        assert_eq!(m.len(), n);
        assert!(m.iter().all(|r| r.len() == n && r.iter().all(|v| *v >= 0)));
    }
    assert_eq!(router.graph_version(), "haversine");
    assert_eq!(
        p.jobs.last().unwrap().required_skills,
        vec!["tail_lift".to_owned()]
    );
}

#[tokio::test]
async fn frozen_session_runs_vrp_core_without_substitution() {
    let app = app();
    let (id, _, f) = frozen(&app).await;
    let (s, run) = call(
        &app,
        "POST",
        &format!("/api/v1/sessions/{id}/solve"),
        Some(json!({ "base_seq": seq(&f), "mode": { "type": "global" }, "time_limit_ms": 2000, "solver": "vrp-core" })),
    )
    .await;
    assert_eq!(s, StatusCode::ACCEPTED, "{run}");
    assert_eq!(run["solver"], "vrp-core");
    assert!(run["substituted_from"].is_null());
    let req = Request::get(format!(
        "/api/v1/sessions/{id}/runs/{}/events",
        run["run_id"].as_str().unwrap()
    ))
    .body(Body::empty())
    .unwrap();
    let body = app
        .clone()
        .oneshot(req)
        .await
        .unwrap()
        .into_body()
        .collect()
        .await
        .unwrap()
        .to_bytes();
    let text = String::from_utf8_lossy(&body);
    assert!(text.contains("event: completed"), "{text}");
}
