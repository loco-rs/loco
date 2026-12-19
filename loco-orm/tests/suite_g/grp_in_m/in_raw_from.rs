//! Unit IN (D768): `Query::from_raw`, Rails `Model.from("edges /*! USE INDEX (..) */")`. The text
//! follows `FROM` as it is; a `DELETE`/`UPDATE` has no `FROM` to hint and leaves it out. Runs on
//! SQLite always and PostgreSQL when `ORM_PG_URL` is set. `docs/guide/querying.md` §182.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::{raw, StatementEvent};

#[model(table_name = "in_rf_edges")]
pub struct Edge {
    pub id: Id<Edge>,
    pub sink_id: i32,
}

const SQLITE_DDL: [&str; 1] =
    ["CREATE TABLE in_rf_edges (id INTEGER PRIMARY KEY AUTOINCREMENT, sink_id INTEGER NOT NULL)"];

const POSTGRES_DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS in_rf_edges",
    "CREATE TABLE in_rf_edges (id bigserial PRIMARY KEY, sink_id integer NOT NULL)",
];

fn watch(db: &Db) -> Arc<Mutex<Vec<String>>> {
    let log: Arc<Mutex<Vec<String>>> = Arc::default();
    let sink = log.clone();
    db.on_statement(move |e: &StatementEvent<'_>| {
        if !e.is_transaction_control() {
            sink.lock().unwrap().push(e.sql().to_owned());
        }
    });
    log
}

fn hinted() -> Query<Edge, Edge, ()> {
    Edge::query().from_raw("in_rf_edges /*! USE INDEX (PRIMARY) */")
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for s in ddl {
        raw::execute(s).run().on(db).await?;
    }
    let log = watch(db);
    for sink in [1, 4, 7] {
        Edge::new().set(Edge::sink_id, sink).create().on(db).await?;
    }
    log.lock().unwrap().clear();

    // The text is written after `FROM` as it is; the count is the same as without it.
    assert_eq!(hinted().count().on(db).await?, 3);
    assert_eq!(
        hinted().filter(Edge::sink_id.lt(5)).count().on(db).await?,
        2
    );
    let sql = log.lock().unwrap().clone();
    assert!(
        sql[0].contains("FROM in_rf_edges /*! USE INDEX (PRIMARY) */"),
        "{sql:?}"
    );
    assert!(
        sql[1].contains("FROM in_rf_edges /*! USE INDEX (PRIMARY) */ WHERE"),
        "{sql:?}"
    );

    // Without the source, the table is quoted as always.
    log.lock().unwrap().clear();
    assert_eq!(Edge::query().count().on(db).await?, 3);
    assert!(log.lock().unwrap()[0].contains("FROM \"in_rf_edges\""));

    // Rows read through it are whole records.
    let rows = hinted().order(Edge::sink_id).all().on(db).await?;
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].sink_id, 1);

    // A `DELETE` has no `FROM` to hint: the source is left out and the filter still applies.
    log.lock().unwrap().clear();
    let gone = hinted()
        .filter(Edge::sink_id.gt(5))
        .delete_all()
        .on(db)
        .await?;
    assert_eq!(gone, 1);
    let sql = log.lock().unwrap().clone();
    assert!(!sql[0].contains("USE INDEX"), "{sql:?}");
    assert!(sql[0].starts_with("DELETE FROM \"in_rf_edges\""), "{sql:?}");
    assert_eq!(Edge::query().count().on(db).await?, 2);
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("in_raw_from: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    raw::execute("DROP TABLE in_rf_edges").run().on(&db).await?;
    Ok(())
}
