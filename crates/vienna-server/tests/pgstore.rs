#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![allow(clippy::assert_is_empty)] // plain asserts read better in tests
#![allow(clippy::print_stdout)] // prints SKIPPED without a database
//! `PgStore` and `MemStore` share one behavioural test; Postgres only when `DATABASE_URL` works.

use std::time::Duration;

use uuid::Uuid;
use vienna_server::store::{EntryRecord, MemStore, PgStore, RunRecord, RunResult, SessionRecord, Store};
use vrp_domain::testkit::five;
use vrp_domain::{EntryLabel, Kpis, Plan, ShiftState, SolveMode};

fn entry(seq: u32) -> EntryRecord {
    let p = five();
    EntryRecord {
        seq,
        label: EntryLabel::new("move", &[("job", "J1")]),
        origin: if seq == 0 { "baseline" } else { "manual" }.into(),
        problem_rev: 0,
        plan: Plan::empty(&p),
        shift: ShiftState::default(),
        kpis: Kpis::default(),
    }
}

async fn exercise(store: &dyn Store) {
    let id = Uuid::new_v4();
    let rec = SessionRecord {
        id,
        scenario_id: "s".into(),
        graph_version: "g1".into(),
        cursor: 0,
    };
    store.create_session(&rec, &five(), &entry(0)).await.unwrap();
    assert_eq!(store.get_session(id).await.unwrap().unwrap().cursor, 0);
    for s in 1..=3 {
        store.append_entry(id, &entry(s), 200).await.unwrap();
    }
    assert_eq!(store.get_session(id).await.unwrap().unwrap().cursor, 3);
    // move the cursor back and append: entries above the cursor are truncated
    store.set_cursor(id, 1).await.unwrap();
    store.append_entry(id, &entry(4), 200).await.unwrap();
    let seqs: Vec<u32> = store
        .list_entries(id)
        .await
        .unwrap()
        .iter()
        .map(|e| e.seq)
        .collect();
    assert_eq!(seqs, vec![0, 1, 4]);
    assert!(store.get_entry(id, 4).await.unwrap().is_some());
    assert!(store.get_entry(id, 2).await.unwrap().is_none());
    // history cap keeps the baseline
    store.append_entry(id, &entry(5), 3).await.unwrap();
    let seqs: Vec<u32> = store
        .list_entries(id)
        .await
        .unwrap()
        .iter()
        .map(|e| e.seq)
        .collect();
    assert_eq!(seqs, vec![0, 4, 5]);
    // problem revisions
    let mut p1 = five();
    p1.scenario_id = "rev1".into();
    store.put_problem_rev(id, 1, &p1).await.unwrap();
    assert_eq!(
        store.get_problem_rev(id, 1).await.unwrap().unwrap().scenario_id,
        "rev1"
    );
    assert_eq!(store.list_problem_revs(id).await.unwrap().len(), 2);
    // runs
    let run = RunRecord {
        id: Uuid::new_v4(),
        session_id: id,
        solver: "local-search".into(),
        substituted_from: None,
        mode: SolveMode::Global,
        time_limit_ms: 2000,
        initial_cost: 1.0,
    };
    store.insert_run(&run).await.unwrap();
    store
        .finish_run(
            run.id,
            &RunResult {
                status: "completed",
                generations: Some(5),
                final_cost: Some(0.5),
                applied: Some(true),
                result_seq: Some(5),
                convergence: Some(serde_json::json!([[0, 1.0]])),
            },
        )
        .await
        .unwrap();
    // cleanup
    let other = Uuid::new_v4();
    let rec2 = SessionRecord {
        id: other,
        scenario_id: "s".into(),
        graph_version: "g0".into(),
        cursor: 0,
    };
    store.create_session(&rec2, &five(), &entry(0)).await.unwrap();
    assert!(store.delete_other_graph_versions("g1").await.unwrap() >= 1);
    assert!(store.get_session(other).await.unwrap().is_none());
    assert!(store.count_sessions().await.unwrap() >= 1);
    tokio::time::sleep(Duration::from_millis(20)).await;
    assert!(store.delete_expired(Duration::ZERO).await.unwrap() >= 1);
    assert!(store.get_session(id).await.unwrap().is_none());
}

#[tokio::test]
async fn mem_store_behaviour() {
    exercise(&MemStore::new()).await;
}

#[tokio::test]
async fn pg_store_behaviour() {
    let Ok(url) = std::env::var("DATABASE_URL") else {
        println!("SKIPPED: no database");
        return;
    };
    match PgStore::connect(&url).await {
        Ok(store) => exercise(&store).await,
        Err(e) => println!("SKIPPED: no database ({e})"),
    }
}
