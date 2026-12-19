//! `preventing_writes()` beyond the ST basics (unit BK, D891): Rails
//! `adapter_prevent_writes_test` / `base_prevent_writes_test` behaviours: the verb list per
//! dialect, EXPLAIN, an empty transaction, the guard over a transaction, the predicate, and
//! `Error::ReadOnly` never reaching the database. SQLite always; PG with `ORM_PG_URL`.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "bk_pw_items")]
pub struct Item {
    pub id: Id<Item>,
    pub name: String,
}

async fn run(db: &Db, ddl: &[&str], reads: &[&str]) {
    for s in ddl {
        raw::execute(s).run().on(db).await.unwrap();
    }
    let guard = db.preventing_writes();
    assert!(guard.is_preventing_writes() && !db.is_preventing_writes());

    // Reads of every kind pass: explain, a parenthesised select, plus the dialect's own.
    for sql in ["EXPLAIN SELECT * FROM bk_pw_items", "SELECT 1"]
        .iter()
        .chain(reads)
    {
        raw::execute(sql)
            .run()
            .on(&guard)
            .await
            .map_or_else(|e| panic!("{sql}: {e:?}"), |_| ());
    }
    assert_eq!(Item::query().count().on(&guard).await.unwrap(), 0);

    // REPLACE, DDL and DELETE are writes.
    for sql in [
        "REPLACE INTO bk_pw_items(name) VALUES ('x')",
        "DELETE FROM bk_pw_items",
        "DROP TABLE bk_pw_items",
        "CREATE TABLE bk_other (id integer)",
        "TRUNCATE bk_pw_items",
    ] {
        let out = raw::execute(sql).run().on(&guard).await;
        assert!(matches!(out, Err(Error::ReadOnly { .. })), "{sql}: {out:?}");
    }
    assert_eq!(
        Error::read_only("").to_string(),
        "connection is read-only",
        "typed error text"
    );

    // An empty transaction is no write; a write in a guarded transaction is refused and
    // rolls the block back.
    let empty: Result<()> = db
        .transaction(async |tx| {
            let _g = tx.preventing_writes();
            Ok(())
        })
        .await;
    empty.unwrap();
    let out: Result<()> = db
        .transaction(async |tx| {
            let g = tx.preventing_writes();
            Item::new()
                .set(Item::name, "a")
                .create()
                .on(&g)
                .await
                .map(|_| ())
        })
        .await;
    assert!(matches!(out, Err(Error::ReadOnly { .. })), "{out:?}");
    assert_eq!(Item::query().count().on(db).await.unwrap(), 0);

    // The same connection writes again once the guard is out of the picture.
    Item::new()
        .set(Item::name, "b")
        .create()
        .on(db)
        .await
        .unwrap();
    assert_eq!(Item::query().count().on(&guard).await.unwrap(), 1);
}

#[tokio::test]
async fn sqlite_prevent_writes_verbs() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    run(
        &db,
        &["CREATE TABLE bk_pw_items (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)"],
        &["PRAGMA table_info(bk_pw_items)", "SAVEPOINT s", "RELEASE s"],
    )
    .await;
}

#[tokio::test]
async fn postgres_prevent_writes_verbs() {
    let Ok(url) = crate::common::pg_server_url() else {
        eprintln!("ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    run(
        &db,
        &[
            "DROP TABLE IF EXISTS bk_pw_items",
            "CREATE TABLE bk_pw_items (id bigserial PRIMARY KEY, name text NOT NULL)",
        ],
        &["SHOW search_path", "SET lock_timeout = 0", "(SELECT 1)"],
    )
    .await;
    raw::execute("DROP TABLE bk_pw_items")
        .run()
        .on(&db)
        .await
        .unwrap();
}
