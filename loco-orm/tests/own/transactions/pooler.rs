//! Behind PgBouncer in transaction mode, where a connection has another server process for each
//! transaction. Needs `ORM_PGBOUNCER_URL`, with `max_prepared_statements` on and the startup
//! parameters `extra_float_digits` and `options` ignored.
use std::time::Duration;

use loco_orm::prelude::*;
use loco_orm::{raw, ConnectOptions};

/// A statement nobody waits for any more is not cancelled by the number of a process that works
/// for someone else by now.
#[tokio::test]
async fn an_abandoned_statement_stops_no_other_client() {
    let Ok(url) = std::env::var("ORM_PGBOUNCER_URL") else {
        return;
    };
    let mut clients = Vec::new();
    for _ in 0..8 {
        let options = ConnectOptions::new(&url).max_connections(1);
        let db = Db::connect_with(options).await.unwrap();
        clients.push(tokio::spawn(async move {
            let mut errors = Vec::new();
            for turn in 0..40 {
                let sleep = raw::execute("SELECT pg_sleep(0.05)").run().on(&db);
                if turn % 2 == 0 {
                    let _ = tokio::time::timeout(Duration::from_millis(10), sleep).await;
                } else if let Err(error) = sleep.await {
                    errors.push(error.to_string());
                }
            }
            errors
        }));
    }
    for client in clients {
        assert_eq!(client.await.unwrap(), Vec::<String>::new());
    }
}

/// A statement with no values bound is not kept prepared, and still does not run as the one
/// another client sent.
#[tokio::test]
async fn a_statement_without_values_is_run_as_written() {
    let Ok(url) = std::env::var("ORM_PGBOUNCER_URL") else {
        return;
    };
    let options = ConnectOptions::new(&url).max_connections(8);
    let db = Db::connect_with(options).await.unwrap();
    super::run(&db, "DROP TABLE IF EXISTS own_pooled").await;
    super::run(&db, "CREATE TABLE own_pooled (name text)").await;
    let writers = (0..8).map(|client| {
        let db = db.clone();
        tokio::spawn(async move {
            for n in 0..50 {
                let sql = format!("INSERT INTO own_pooled VALUES ('{client}-{n}')");
                raw::execute(&sql).run().on(&db).await.unwrap();
            }
        })
    });
    for writer in writers.collect::<Vec<_>>() {
        writer.await.unwrap();
    }
    let names = raw::select_all("SELECT count(DISTINCT name) FROM own_pooled");
    let names = names.run().on(&db).await.unwrap();
    assert_eq!(names.rows()[0], [raw::Cast::Int(400)]);
}
