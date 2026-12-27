//! Rails `adapter_prevent_writes_test` rows not pinned elsewhere: comments in
//! front of a statement do not change whether it reads or writes, a read-only comment keyword
//! inside a comment does not make an insert a read, a CTE read passes, and a SQLite file opened
//! with `read_only(true)` refuses writes as a database error (`SQLite3::ReadOnlyException`) while the default opens writable.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::scratch;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{is_read_statement, ConnectOptions, Error};

const READS: &[&str] = &[
    "SELECT 1",
    "/* a comment */ SELECT 1",
    "-- a comment\nSELECT 1",
    "-- one\n-- two\nSELECT 1",
    "/* x */ /* y */ -- z\n SELECT 1",
    "WITH c AS (SELECT 1 AS n) SELECT n FROM c",
];

const WRITES: &[&str] = &[
    "INSERT INTO ea_pw_rows(name) VALUES ('a')",
    "/* a comment */ INSERT INTO ea_pw_rows(name) VALUES ('a')",
    "-- a comment\nINSERT INTO ea_pw_rows(name) VALUES ('a')",
    "-- one\n-- two\nINSERT INTO ea_pw_rows(name) VALUES ('a')",
    "/* SELECT */ INSERT INTO ea_pw_rows(name) VALUES ('a')",
    "-- SELECT\nINSERT INTO ea_pw_rows(name) VALUES ('a')",
    "/* SELECT 1 */ UPDATE ea_pw_rows SET name = 'b'",
    "/* SELECT 1 */ DELETE FROM ea_pw_rows",
];

#[test]
fn classifier_ignores_comments_and_their_contents() {
    for sql in READS.iter().chain(&["(SELECT 1)"]) {
        assert!(is_read_statement(sql), "{sql:?} reads");
    }
    // PostgreSQL's comments nest and SQLite's do not: a write for one of them is no read.
    let nested = [
        "/* a /* b */ SELECT */ DELETE FROM ea_pw_rows",
        "/* a /* b */ DELETE FROM ea_pw_rows -- */ SELECT 1",
    ];
    for sql in WRITES.iter().chain(&nested) {
        assert!(!is_read_statement(sql), "{sql:?} writes");
    }
}

async fn through_the_guard(db: &Db) {
    let guard = db.preventing_writes();
    for sql in READS {
        raw::execute(sql)
            .run()
            .on(&guard)
            .await
            .map_or_else(|e| panic!("{sql:?}: {e:?}"), |_| ());
    }
    for sql in WRITES {
        let out = raw::execute(sql).run().on(&guard).await;
        assert!(
            matches!(out, Err(Error::ReadOnly { .. })),
            "{sql:?}: {out:?}"
        );
    }
    let (n,): (i64,) = raw::query("SELECT count(*) FROM ea_pw_rows")
        .one()
        .on(db)
        .await
        .unwrap();
    assert_eq!(n, 0, "nothing reached the database");
}

#[tokio::test]
async fn sqlite_comment_prefixed_statements_through_the_guard() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    raw::execute("CREATE TABLE ea_pw_rows (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT)")
        .run()
        .on(&db)
        .await
        .unwrap();
    through_the_guard(&db).await;
}

#[tokio::test]
async fn postgres_comment_prefixed_statements_through_the_guard() {
    let Ok(url) = crate::common::pg_test_url() else {
        eprintln!("ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    raw::execute("DROP TABLE IF EXISTS ea_pw_rows")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("CREATE TABLE ea_pw_rows (id bigserial PRIMARY KEY, name text)")
        .run()
        .on(&db)
        .await
        .unwrap();
    through_the_guard(&db).await;
    raw::execute("DROP TABLE ea_pw_rows")
        .run()
        .on(&db)
        .await
        .unwrap();
}

#[tokio::test]
async fn sqlite_read_only_option_true_false_and_unspecified() {
    let dir = scratch::path(format!("ea_pw_ro_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let url = format!("sqlite://{}", dir.join("ro.sqlite3").display());

    // Unspecified: writable.
    let db = Db::connect(&url).await.unwrap();
    raw::execute("CREATE TABLE ea_pw_rows (id INTEGER PRIMARY KEY, name TEXT)")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("INSERT INTO ea_pw_rows(name) VALUES ('a')")
        .run()
        .on(&db)
        .await
        .unwrap();
    drop(db);

    // Explicitly false: writable.
    let db = Db::connect_with(ConnectOptions::new(&url).read_only(false))
        .await
        .unwrap();
    raw::execute("INSERT INTO ea_pw_rows(name) VALUES ('b')")
        .run()
        .on(&db)
        .await
        .unwrap();
    drop(db);

    // True: reads work, every write is the typed read-only error.
    let ro = Db::connect_with(ConnectOptions::new(&url).read_only(true))
        .await
        .unwrap();
    let (n,): (i64,) = raw::query("SELECT count(*) FROM ea_pw_rows")
        .one()
        .on(&ro)
        .await
        .unwrap();
    assert_eq!(n, 2);
    for sql in [
        "INSERT INTO ea_pw_rows(name) VALUES ('c')",
        "UPDATE ea_pw_rows SET name = 'z'",
        "DELETE FROM ea_pw_rows",
    ] {
        let out = raw::execute(sql).run().on(&ro).await;
        // Rails: `StatementInvalid` (`SQLite3::ReadOnlyException`), not `ReadOnlyError`.
        assert!(matches!(out, Err(Error::Database(_))), "{sql}: {out:?}");
    }
    drop(ro);
    let _ = std::fs::remove_dir_all(&dir);
}
