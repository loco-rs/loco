//! Raw statement layer (D776): `raw::exec_query` (columns of an empty read, affected rows of a
//! write, `RETURNING` rows) and `raw::insert` (the new id: `RETURNING`, the connection's own
//! counter, a caller-chosen id). Rails: `adapter_test` `exec_query*`, `database_statements_test`,
//! sqlite3/postgresql adapter `exec_insert*`.
//!
//! SQLite always runs; PostgreSQL runs when `ORM_PG_URL` is set.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

async fn scenario(db: &Db, serial: &str) {
    let t = format!("in_raw_{}", std::process::id());
    raw::execute(&format!("DROP TABLE IF EXISTS {t}"))
        .run()
        .on(db)
        .await
        .unwrap();
    raw::execute(&format!(
        "CREATE TABLE {t} (id {serial}, title varchar(40), n bigint)"
    ))
    .run()
    .on(db)
    .await
    .unwrap();
    let ph = |i: usize| {
        if db.dialect() == loco_orm::error::Dialect::Postgres {
            format!("${i}")
        } else {
            "?".to_owned()
        }
    };

    // An empty read still names its columns.
    let empty = raw::exec_query(&format!("SELECT id, title AS t2, n FROM {t}"))
        .run()
        .on(db)
        .await
        .unwrap();
    assert!(empty.is_empty());
    assert_eq!(empty.columns(), ["id", "t2", "n"]);
    // PostgreSQL reports a read's row count (`PG::Result#cmd_tuples`, Rails' `affected_rows`); SQLite has none.
    let rows_of_a_read = (db.dialect() == loco_orm::error::Dialect::Postgres).then_some(0);
    assert_eq!(empty.affected_rows(), rows_of_a_read);

    // The same with a bind in the text.
    let empty = raw::exec_query(&format!("SELECT id FROM {t} WHERE n = {}", ph(1)))
        .bind(7_i64)
        .run()
        .on(db)
        .await
        .unwrap();
    assert_eq!(empty.columns(), ["id"]);

    // A write has no columns and counts its rows.
    let w = raw::exec_query(&format!(
        "INSERT INTO {t} (title, n) VALUES ({}, {})",
        ph(1),
        ph(2)
    ))
    .bind("a")
    .bind(1_i64)
    .run()
    .on(db)
    .await
    .unwrap();
    assert!(w.columns().is_empty());
    assert!(w.is_empty());
    assert_eq!(w.affected_rows(), Some(1));

    // RETURNING keeps its rows and counts them.
    let w = raw::exec_query(&format!(
        "INSERT INTO {t} (title, n) VALUES ('b', 2), ('c', 3) RETURNING id, title"
    ))
    .run()
    .on(db)
    .await
    .unwrap();
    assert_eq!(w.columns(), ["id", "title"]);
    assert_eq!(w.len(), 2);
    assert_eq!(w.affected_rows(), Some(2));

    let u = raw::exec_query(&format!("UPDATE {t} SET n = n + 10 WHERE n > 1"))
        .run()
        .on(db)
        .await
        .unwrap();
    assert_eq!(u.affected_rows(), Some(2));
    let d = raw::exec_query(&format!("DELETE FROM {t} WHERE n = 1"))
        .run()
        .on(db)
        .await
        .unwrap();
    assert_eq!(d.affected_rows(), Some(1));

    // A WITH read keeps its columns when empty.
    let c = raw::exec_query(&format!(
        "WITH x AS (SELECT id, n FROM {t} WHERE n < 0) SELECT * FROM x"
    ))
    .run()
    .on(db)
    .await
    .unwrap();
    assert_eq!(c.columns(), ["id", "n"]);

    // insert: RETURNING.
    let id1 = raw::insert(&format!("INSERT INTO {t} (title, n) VALUES ({}, 0)", ph(1)))
        .bind("r")
        .returning("id")
        .run()
        .on(db)
        .await
        .unwrap()
        .unwrap();
    assert!(id1 > 0);

    // insert with the connection's counter (insert_returning: false), on one connection.
    let conn = db.acquire().await.unwrap();
    let id2 = raw::insert(&format!("INSERT INTO {t} (title, n) VALUES ('s', 0)"))
        .read_back(&t, "id")
        .run()
        .on(&conn)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(id2, id1 + 1);

    // DEFAULT VALUES on an all-default table, both ways.
    let t2 = format!("{t}_d");
    raw::execute(&format!("DROP TABLE IF EXISTS {t2}"))
        .run()
        .on(&conn)
        .await
        .unwrap();
    raw::execute(&format!("CREATE TABLE {t2} (id {serial})"))
        .run()
        .on(&conn)
        .await
        .unwrap();
    let a = raw::insert(&format!("INSERT INTO {t2} DEFAULT VALUES"))
        .returning("id")
        .run()
        .on(&conn)
        .await
        .unwrap()
        .unwrap();
    let b = raw::insert(&format!("INSERT INTO {t2} DEFAULT VALUES"))
        .read_back(&t2, "id")
        .run()
        .on(&conn)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(b, a + 1);
    drop(conn);

    // A chosen id comes back untouched, with or without RETURNING.
    let chosen = raw::insert(&format!(
        "INSERT INTO {t} (id, title, n) VALUES (900, 'z', 0)"
    ))
    .id_value(900)
    .run()
    .on(db)
    .await
    .unwrap();
    assert_eq!(chosen, Some(900));
    let zero = raw::insert(&format!(
        "INSERT INTO {t} (id, title, n) VALUES (0, 'zero', 0)"
    ))
    .returning("id")
    .run()
    .on(db)
    .await
    .unwrap();
    assert_eq!(zero, Some(0));

    raw::execute(&format!("DROP TABLE {t2}"))
        .run()
        .on(db)
        .await
        .unwrap();
    raw::execute(&format!("DROP TABLE {t}"))
        .run()
        .on(db)
        .await
        .unwrap();
}

#[tokio::test]
async fn sqlite_exec_query_and_insert() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    scenario(&db, "integer PRIMARY KEY AUTOINCREMENT").await;
}

#[tokio::test]
async fn postgres_exec_query_and_insert() {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("in_raw_statements: ORM_PG_URL is not set; skipped");
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    scenario(&db, "bigserial PRIMARY KEY").await;
}
