//! Unit XA (D1858): statement counts the benchmark (`loco-orm-corpus/scripts/stmt_bench.py`) relies on.
//! A lookup of several rows by an `IN` list is one statement, and an upsert reflects its conflict target
//! once per pool (Rails' schema cache) and then sends one statement each. SQLite always, PostgreSQL when
//! `ORM_PG_URL` is set.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::common;

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

#[model(table_name = "xa_counts")]
pub struct Count {
    pub id: Id<Count>,
    pub code: String,
    pub hits: i32,
}

fn watch(db: &Db) -> Arc<Mutex<Vec<String>>> {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&seen);
    db.on_statement(move |event| sink.lock().unwrap().push(event.sql().to_owned()));
    seen
}

fn data(seen: &Arc<Mutex<Vec<String>>>) -> Vec<String> {
    let all = std::mem::take(&mut *seen.lock().unwrap());
    all.into_iter()
        .filter(|s| {
            let u = s.to_ascii_uppercase();
            !(u.starts_with("BEGIN")
                || u.starts_with("COMMIT")
                || u.starts_with("ROLLBACK")
                || u.starts_with("SAVEPOINT")
                || u.starts_with("RELEASE")
                || u.contains("SQLITE_MASTER")
                || u.contains("PRAGMA_")
                || u.contains("PG_")
                || u.contains("INFORMATION_SCHEMA"))
        })
        .collect()
}

#[tokio::test]
async fn an_in_list_lookup_is_one_statement_and_an_upsert_reflects_once() {
    for db in common::dbs("xa_stmt_counts").await {
        raw::execute("DROP TABLE IF EXISTS xa_counts")
            .run()
            .on(&db)
            .await
            .unwrap();
        let id = if db.dialect() == Dialect::Postgres {
            "id bigserial PRIMARY KEY"
        } else {
            "id INTEGER PRIMARY KEY AUTOINCREMENT"
        };
        raw::execute(&format!(
            "CREATE TABLE xa_counts ({id}, code varchar(10) NOT NULL UNIQUE, hits integer NOT NULL)"
        ))
        .run()
        .on(&db)
        .await
        .unwrap();
        for (code, hits) in [("a", 1), ("b", 2), ("c", 3)] {
            Count::new()
                .set(Count::code, code)
                .set(Count::hits, hits)
                .create()
                .on(&db)
                .await
                .unwrap();
        }
        let seen = watch(&db);
        let rows = Count::filter(Count::code.in_list(["a", "c"]))
            .all()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(data(&seen).len(), 1, "one SELECT for the IN list");

        // The first upsert on a conflict target reads the schema once; the data statement is one.
        Count::upsert(Count::new().set(Count::code, "a").set(Count::hits, 10))
            .on_conflict(Count::code)
            .update_all_columns()
            .run()
            .on(&db)
            .await
            .unwrap();
        let first = data(&seen);
        assert_eq!(
            first.len(),
            1,
            "the first upsert is one data statement: {first:?}"
        );
        let before = seen.lock().unwrap().len();
        Count::upsert(Count::new().set(Count::code, "b").set(Count::hits, 20))
            .on_conflict(Count::code)
            .update_all_columns()
            .run()
            .on(&db)
            .await
            .unwrap();
        let after: Vec<String> = seen.lock().unwrap()[before..].to_vec();
        assert_eq!(
            after.len(),
            1,
            "the second upsert reflects nothing: {after:?}"
        );
    }
}
