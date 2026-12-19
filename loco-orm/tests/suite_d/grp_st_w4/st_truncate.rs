//! `adapter_test#test_truncate`, `test_truncate_tables`, `test_reset_table_with_non_integer_pk` (ST, D1418).
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::scratch;
use loco_orm::migrate::DatabaseTasks;
use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "st_tr_a")]
pub struct TrA {
    pub id: Id<TrA>,
    pub name: String,
}

async fn count(db: &Db, table: &str) -> i64 {
    raw::query::<(i64,)>(&format!("SELECT count(*) FROM {table}"))
        .one()
        .on(db)
        .await
        .unwrap()
        .0
}

async fn run(url: &str) {
    let db = Db::connect(url).await.unwrap();
    let pk = if url.starts_with("sqlite") {
        "integer primary key autoincrement"
    } else {
        "bigserial primary key"
    };
    for t in ["st_tr_a", "st_tr_b", "st_tr_c", "st_tr_t"] {
        raw::execute(&format!("DROP TABLE IF EXISTS {t}"))
            .run()
            .on(&db)
            .await
            .unwrap();
    }
    for t in ["st_tr_a", "st_tr_b", "st_tr_c"] {
        raw::execute(&format!("CREATE TABLE {t} (id {pk}, name text not null)"))
            .run()
            .on(&db)
            .await
            .unwrap();
        raw::execute(&format!("INSERT INTO {t} (name) VALUES ('x'), ('y')"))
            .run()
            .on(&db)
            .await
            .unwrap();
    }
    raw::execute("CREATE TABLE st_tr_t (code text primary key, n integer)")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("INSERT INTO st_tr_t VALUES ('a', 1)")
        .run()
        .on(&db)
        .await
        .unwrap();

    // truncate(table): that table only, identity restarts.
    DatabaseTasks::truncate(&db, "st_tr_b").await.unwrap();
    assert_eq!(count(&db, "st_tr_b").await, 0);
    assert_eq!(count(&db, "st_tr_a").await, 2);
    raw::execute("INSERT INTO st_tr_b (name) VALUES ('z')")
        .run()
        .on(&db)
        .await
        .unwrap();
    let (id,) = raw::query::<(i64,)>("SELECT id FROM st_tr_b")
        .one()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(id, 1);

    // truncate_tables(a, c)
    DatabaseTasks::truncate_tables(&db, &["st_tr_a", "st_tr_c"])
        .await
        .unwrap();
    assert_eq!(count(&db, "st_tr_a").await, 0);
    assert_eq!(count(&db, "st_tr_c").await, 0);
    assert_eq!(count(&db, "st_tr_b").await, 1);

    // typed form
    TrA::new()
        .set(TrA::name, "q")
        .create()
        .on(&db)
        .await
        .unwrap();
    DatabaseTasks::truncate_model::<TrA>(&db).await.unwrap();
    assert_eq!(count(&db, "st_tr_a").await, 0);

    // non-integer primary key: no sequence to reset, truncate still works and the key is reusable.
    DatabaseTasks::truncate(&db, "st_tr_t").await.unwrap();
    assert_eq!(count(&db, "st_tr_t").await, 0);
    raw::execute("INSERT INTO st_tr_t VALUES ('a', 2)")
        .run()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(count(&db, "st_tr_t").await, 1);
}

#[tokio::test]
async fn truncate_single_many_typed_and_text_pk() {
    let dir = scratch::path(format!("st_tr_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    run(&format!("sqlite://{}/t.sqlite3?mode=rwc", dir.display())).await;
    if let Ok(url) = crate::common::pg_url() {
        run(&url).await;
    }
}
