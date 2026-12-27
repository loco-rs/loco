//! `Db::dump_schema_cache` / `load_schema_cache` (Rails `schema_cache.dump_to` and loading a
//! dump): a pool that loaded a dump sends no reflection statement for the tables in it.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

#[model(table_name = "d1838_sc")]
pub struct Sc {
    pub id: Id<Sc>,
    pub code: String,
    #[column(default)]
    pub qty: i32,
}

async fn upsert(db: &Db, code: &str, seen: &Arc<AtomicU64>) -> u64 {
    seen.store(0, Ordering::SeqCst);
    Sc::upsert(Sc::new().set(Sc::code, code).set(Sc::qty, 1))
        .on_conflict(Sc::code)
        .update_all_columns()
        .run()
        .on(db)
        .await
        .unwrap();
    seen.load(Ordering::SeqCst)
}

#[tokio::test]
async fn a_loaded_dump_avoids_reflection() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    raw::execute(
        "CREATE TABLE d1838_sc (id INTEGER PRIMARY KEY AUTOINCREMENT, code TEXT NOT NULL UNIQUE, qty INTEGER NOT NULL DEFAULT 0)",
    )
    .run().on(&db)
    .await
    .unwrap();
    let seen = Arc::new(AtomicU64::new(0));
    let counter = Arc::clone(&seen);
    db.on_statement(move |_| {
        counter.fetch_add(1, Ordering::SeqCst);
    });
    let cold = upsert(&db, "a", &seen).await;
    let warm = upsert(&db, "b", &seen).await;
    assert!(warm < cold, "the pool remembers: cold {cold}, warm {warm}");
    let dump = db.dump_schema_cache().await.unwrap();
    assert!(dump.contains("code"), "{dump}");
    db.clear_schema_cache();
    let again = upsert(&db, "c", &seen).await;
    assert_eq!(again, cold);
    db.clear_schema_cache();
    assert!(db.load_schema_cache(&dump).await.unwrap());
    assert_eq!(upsert(&db, "d", &seen).await, warm);
    assert!(db.load_schema_cache("not json").await.is_err());
}
