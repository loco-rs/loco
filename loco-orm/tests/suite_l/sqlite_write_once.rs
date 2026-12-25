//! A write that returns rows has run once it gives the first one. Whatever is odd about the rows, it must
//! not run a second time.
#![cfg(feature = "sqlite")]

use crate::scratch;
use loco_orm::{raw, ConnectOptions, Db};

async fn exec(db: &Db, sql: &str) -> u64 {
    raw::execute(sql).run().on(db).await.unwrap()
}

#[tokio::test]
async fn a_returning_write_runs_once() {
    let path = scratch::path(format!("loco-orm-write-once-{}.db", std::process::id()));
    let url = format!("sqlite://{}", path.display());
    let open = || Db::connect_with(ConnectOptions::new(&url).max_connections(4));
    let (db, other) = (open().await.unwrap(), open().await.unwrap());
    exec(&db, "CREATE TABLE t (id INTEGER PRIMARY KEY, v TEXT)").await;

    // An idle pool: these statements run on the calling thread.
    while db.pool_status().idle == 0 {
        tokio::time::sleep(std::time::Duration::from_millis(1)).await;
    }

    // Text that is not UTF-8.
    let odd = "INSERT INTO t (v) VALUES ('a') RETURNING id, CAST(x'ff61' AS TEXT) AS odd";
    let rows = raw::select_all(odd).run().on(&db).await.unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(exec(&db, "UPDATE t SET v = v").await, 1);

    // Another connection adds a column between two runs of the same prepared statement.
    let all = "INSERT INTO t (v) VALUES ('b') RETURNING *";
    raw::select_all(all).run().on(&db).await.unwrap();
    exec(&other, "ALTER TABLE t ADD COLUMN w TEXT DEFAULT 'new'").await;
    let rows = raw::select_all(all).run().on(&db).await.unwrap();
    assert_eq!(rows.len(), 1);
    let text = format!("{rows:?}");
    assert!(text.contains("new"), "the new column is there: {text}");
    assert_eq!(exec(&db, "UPDATE t SET v = v").await, 3);
}
