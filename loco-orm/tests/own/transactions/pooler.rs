//! Behind `PgBouncer`, which has another server process for each transaction. `ORM_PGBOUNCER_URL`
//! is a database in transaction mode; the one named like it with `_session` added is in session
//! mode. `need_pgbouncer` in `scripts/gate.sh` has the configuration.
use std::io::Write as _;
use std::time::Duration;

use loco_orm::prelude::*;
use loco_orm::{raw, ConnectOptions, SessionValue};

/// The database in transaction mode. A test without one says so past the capture of its output.
fn pooled(test: &str) -> Option<ConnectOptions> {
    if let Ok(url) = std::env::var("ORM_PGBOUNCER_URL") {
        return Some(ConnectOptions::new(url));
    }
    let _ = writeln!(
        std::io::stderr(),
        "skipped: {test}: ORM_PGBOUNCER_URL not set"
    );
    None
}

fn in_session_mode(test: &str) -> Option<ConnectOptions> {
    pooled(test)?;
    let url = std::env::var("ORM_PGBOUNCER_URL").ok()?;
    let end = url.find('?').unwrap_or(url.len());
    let (database, rest) = url.split_at(end);
    Some(ConnectOptions::new(format!("{database}_session{rest}")))
}

async fn refusal(options: ConnectOptions) -> String {
    match Db::connect_with(options).await {
        Err(error @ Error::Configuration(_)) => error.to_string(),
        other => panic!("{:?}", other.map(drop)),
    }
}

/// Many clients at once, each of which reads back what it asked for and nothing else.
async fn each_client_gets_its_own_rows(options: &ConnectOptions) {
    let mut clients = Vec::new();
    for client in 0..12 {
        let db = Db::connect_with(options.clone().max_connections(1));
        let db = db.await.unwrap();
        clients.push(tokio::spawn(async move {
            for n in 0..40 {
                let mine = format!("{client}-{n}");
                let read = raw::select_all("SELECT $1::text").bind(mine.as_str());
                let read = read.run().on(&db).await.unwrap();
                assert_eq!(read.rows()[0], [raw::Cast::Text(mine.clone())]);
                let read = raw::select_all(&format!("SELECT '{mine}'"));
                let read = read.run().on(&db).await.unwrap();
                assert_eq!(read.rows()[0], [raw::Cast::Text(mine)]);
            }
        }));
    }
    for client in clients {
        client.await.unwrap();
    }
}

#[tokio::test]
async fn no_client_gets_the_rows_of_another() {
    let Some(options) = pooled("no_client_gets_the_rows_of_another") else {
        return;
    };
    each_client_gets_its_own_rows(&options).await;
    each_client_gets_its_own_rows(&options.statement_cache_capacity(1)).await;
}

/// What `query_log_request_id` does to an app: every statement still has a name on the wire.
#[tokio::test]
async fn nor_with_prepared_statements_off() {
    let Some(options) = pooled("nor_with_prepared_statements_off") else {
        return;
    };
    each_client_gets_its_own_rows(&options.prepared_statements(false)).await;
}

/// One in session mode does not track prepared statements, and could as well be one that mixes
/// them up: it takes the caller's word.
#[tokio::test]
async fn a_pooler_that_does_not_track_statements_is_refused() {
    let Some(options) = in_session_mode("a_pooler_that_does_not_track_statements_is_refused")
    else {
        return;
    };
    let error = refusal(options.clone()).await;
    for part in [
        "rows of another client",
        "max_prepared_statements",
        "session_pooler: true",
    ] {
        assert!(error.contains(part), "{error}");
    }
    assert_eq!(
        refusal(options.clone().prepared_statements(false)).await,
        error
    );

    let options = options.session_pooler(true).max_connections(1);
    let set = options.session_variable("work_mem", SessionValue::text("7MB"));
    let db = Db::connect_with(set.lock_timeout(Some(Duration::from_secs(9))));
    let db = db.await.unwrap();
    // The startup options, which the pooler dropped, are set afterwards.
    let shown = raw::select_all(
        "SELECT current_setting('lock_timeout'), current_setting('statement_timeout'), \
         current_setting('intervalstyle'), current_setting('work_mem')",
    );
    let shown = shown.run().on(&db).await.unwrap();
    let texts = ["9s", "30s", "iso_8601", "7MB"].map(|text| raw::Cast::Text(text.into()));
    assert_eq!(shown.rows()[0], texts);
}

/// `SET` would reach whichever server process answers, and stay there for other clients.
#[tokio::test]
async fn a_session_variable_is_refused_in_transaction_mode() {
    let Some(options) = pooled("a_session_variable_is_refused_in_transaction_mode") else {
        return;
    };
    let options = options.session_variable("work_mem", SessionValue::text("7MB"));
    let error = refusal(options).await;
    assert!(
        error.contains("work_mem") && error.contains("ALTER ROLE"),
        "{error}"
    );
}

/// A statement nobody waits for any more is not cancelled by the number of a process that works
/// for someone else by now.
#[tokio::test]
async fn an_abandoned_statement_stops_no_other_client() {
    let Some(options) = pooled("an_abandoned_statement_stops_no_other_client") else {
        return;
    };
    let mut clients = Vec::new();
    for _ in 0..8 {
        let db = Db::connect_with(options.clone().max_connections(1));
        let db = db.await.unwrap();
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
    let Some(options) = pooled("a_statement_without_values_is_run_as_written") else {
        return;
    };
    let db = Db::connect_with(options.max_connections(8)).await.unwrap();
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
