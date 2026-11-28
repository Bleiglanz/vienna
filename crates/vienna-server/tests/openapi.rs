#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! S21: the `OpenAPI` document parses and lists exactly the router's API paths.

use std::collections::BTreeSet;
use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::Value;
use tower::ServiceExt;
use vienna_routing::{Districts, HaversineRouter};
use vienna_server::config::Config;
use vienna_server::state::Blobs;
use vienna_server::store::MemStore;
use vienna_server::{assemble, build_router, engines, paths};

#[tokio::test]
async fn openapi_matches_router() {
    let state = assemble(
        Config::default(),
        Arc::new(HaversineRouter::new()),
        Districts::default(),
        Arc::new(MemStore::new()),
        Blobs::default(),
        engines(),
    )
    .unwrap();
    let app = build_router(state);
    let resp = app
        .clone()
        .oneshot(Request::get(paths::OPENAPI).body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let doc: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert!(doc["openapi"].as_str().unwrap().starts_with("3.1"));
    let documented: BTreeSet<&str> = doc["paths"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    let routed: BTreeSet<&str> = paths::ALL.iter().copied().collect();
    assert_eq!(documented, routed);
    // every routed path is really served (not the API catch-all) for its documented method
    let id = "00000000-0000-4000-8000-000000000000";
    for (path, item) in doc["paths"].as_object().unwrap() {
        for method in item.as_object().unwrap().keys() {
            let uri = path.replace("{id}", id).replace("{run_id}", id);
            let req = Request::builder()
                .method(method.to_uppercase().as_str())
                .uri(&uri)
                .header("content-type", "application/json")
                .body(Body::from("{}"))
                .unwrap();
            let resp = app.clone().oneshot(req).await.unwrap();
            let status = resp.status();
            let body: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes())
                .unwrap_or(Value::Null);
            let catch_all = body["error"]["message"] == "endpoint not found";
            assert!(!catch_all, "{method} {path} → {status} is not routed");
        }
    }
}
