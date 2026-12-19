//! The column lists of INSERT and UPDATE follow the table's column order, not the order the setters were called in
//! (Rails `_insert_record` / `_update_record` over the attribute names; XF, D1865, corpus app `dirty`).
//! SQLite always; Postgres when `ORM_PG_URL` is set.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "xfo_things")]
pub struct Thing {
    pub id: Id<Thing>,
    pub a: String,
    pub b: i32,
    pub c: String,
}

const SQLITE_DDL: [&str; 1] =
    ["CREATE TABLE xfo_things (id INTEGER PRIMARY KEY AUTOINCREMENT, a TEXT NOT NULL, b INTEGER NOT NULL, c TEXT NOT NULL)"];
const POSTGRES_DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS xfo_things",
    "CREATE TABLE xfo_things (id bigserial PRIMARY KEY, a text NOT NULL, b integer NOT NULL, c text NOT NULL)",
];

/// The quoted names an INSERT lists or an UPDATE assigns.
fn names(sql: &str) -> Vec<String> {
    if let Some(rest) = sql.strip_prefix("INSERT INTO ") {
        let open = rest.find('(').unwrap() + 1;
        let close = rest.find(") VALUES").unwrap();
        return rest[open..close]
            .split(',')
            .map(|c| c.trim().trim_matches('"').to_owned())
            .collect();
    }
    let set = &sql[sql.find(" SET ").unwrap() + 5..sql.find(" WHERE ").unwrap_or(sql.len())];
    set.split(", ")
        .filter_map(|p| p.split(" = ").next())
        .map(|c| c.trim_matches('"').to_owned())
        .collect()
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let seen: Arc<Mutex<Vec<String>>> = Arc::default();
    let sink = seen.clone();
    db.on_statement(move |e| {
        let sql = e.sql();
        if sql.starts_with("INSERT ") || sql.starts_with("UPDATE ") {
            sink.lock().unwrap().push(sql.to_owned());
        }
    });
    let thing = Thing::new()
        .set(Thing::c, "z")
        .set(Thing::b, 1)
        .set(Thing::a, "x")
        .create()
        .on(db)
        .await?;
    thing
        .change()
        .set(Thing::c, "w")
        .set(Thing::a, "y")
        .update()
        .on(db)
        .await?;
    let sql = seen.lock().unwrap().clone();
    assert_eq!(names(&sql[0]), ["a", "b", "c"], "INSERT {}", sql[0]);
    assert_eq!(names(&sql[1]), ["a", "c"], "UPDATE {}", sql[1]);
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
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await
}
