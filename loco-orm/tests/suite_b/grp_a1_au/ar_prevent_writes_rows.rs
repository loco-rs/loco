//! `base_prevent_writes_test`, `sqlite3_adapter_prevent_writes_test`,
//! `postgresql_adapter_prevent_writes_test` and the `sqlite3_adapter_test` readonly rows (unit AR,
//! D2022): each test is named after its manifest id. A Rails `while_preventing_writes` block is a
//! `db.preventing_writes()` guard, and `ActiveRecord::ReadOnlyError` is the typed `Error::ReadOnly`
//! (no SQL in its text). SQLite always; the PostgreSQL rows run when `ORM_PG_URL` is set.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]
#![allow(non_snake_case)]

use super::scratch;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::ConnectOptions;

async fn sqlite() -> Db {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    for s in [
        "CREATE TABLE ar_pw (id INTEGER PRIMARY KEY, name TEXT)",
        "INSERT INTO ar_pw(name) VALUES ('a')",
    ] {
        raw::execute(s).run().on(&db).await.unwrap();
    }
    db
}

static PG_LOCK: scratch::Serial = scratch::Serial::new("ar_prevent_writes_rows_PG_LOCK");

async fn pg() -> Option<Db> {
    let url = crate::common::pg_server_url().ok()?;
    let db = Db::connect(&url).await.unwrap();
    for s in [
        "DROP TABLE IF EXISTS ar_pw",
        "CREATE TABLE ar_pw (id bigserial PRIMARY KEY, name text)",
        "INSERT INTO ar_pw(name) VALUES ('a')",
    ] {
        raw::execute(s).run().on(&db).await.unwrap();
    }
    Some(db)
}

async fn refused(db: &Db, sql: &str) {
    let g = db.preventing_writes();
    let out = raw::execute(sql).run().on(&g).await;
    assert!(matches!(out, Err(Error::ReadOnly { .. })), "{sql}: {out:?}");
}

async fn allowed(db: &Db, sql: &str) {
    let g = db.preventing_writes();
    raw::execute(sql)
        .run()
        .on(&g)
        .await
        .map_or_else(|e| panic!("{sql}: {e:?}"), |_| ());
}

/// `refused`/`allowed` on SQLite and, when configured, PostgreSQL.
macro_rules! both {
    ($name:ident, $fn:ident, $sql:expr) => {
        #[tokio::test]
        async fn $name() {
            $fn(&sqlite().await, $sql).await;
        }
    };
}
macro_rules! pg_row {
    ($name:ident, $fn:ident, $sql:expr) => {
        #[tokio::test]
        async fn $name() {
            let _l = PG_LOCK.lock().await;
            if let Some(db) = pg().await {
                $fn(&db, $sql).await;
                raw::execute("DROP TABLE ar_pw")
                    .run()
                    .on(&db)
                    .await
                    .unwrap();
            }
        }
    };
}

// ---- sqlite3_adapter_prevent_writes_test ------------------------------------------------
both!(adapters__sqlite3__sqlite3_adapter_prevent_writes__test_errors_when_an_insert_query_is_called_while_preventing_writes, refused, "INSERT INTO ar_pw(name) VALUES ('b')");
both!(adapters__sqlite3__sqlite3_adapter_prevent_writes__test_errors_when_an_update_query_is_called_while_preventing_writes, refused, "UPDATE ar_pw SET name = 'b' WHERE id = 1");
both!(adapters__sqlite3__sqlite3_adapter_prevent_writes__test_errors_when_a_delete_query_is_called_while_preventing_writes, refused, "DELETE FROM ar_pw WHERE id = 1");
both!(adapters__sqlite3__sqlite3_adapter_prevent_writes__test_errors_when_a_replace_query_is_called_while_preventing_writes, refused, "REPLACE INTO ar_pw(name) VALUES ('b')");
both!(adapters__sqlite3__sqlite3_adapter_prevent_writes__test_doesnt_error_when_a_select_query_is_called_while_preventing_writes, allowed, "SELECT * FROM ar_pw");
both!(adapters__sqlite3__sqlite3_adapter_prevent_writes__test_doesnt_error_when_a_read_query_with_leading_chars_is_called_while_preventing_writes, allowed, "\t\r\n /*action:index*/\n SELECT * FROM ar_pw");

// ---- postgresql_adapter_prevent_writes_test ---------------------------------------------
pg_row!(adapters__postgresql__postgresql_adapter_prevent_writes__test_errors_when_an_insert_query_is_called_while_preventing_writes, refused, "INSERT INTO ar_pw(name) VALUES ('b')");
pg_row!(adapters__postgresql__postgresql_adapter_prevent_writes__test_errors_when_an_update_query_is_called_while_preventing_writes, refused, "UPDATE ar_pw SET name = 'b' WHERE id = 1");
pg_row!(adapters__postgresql__postgresql_adapter_prevent_writes__test_errors_when_a_delete_query_is_called_while_preventing_writes, refused, "DELETE FROM ar_pw WHERE id = 1");
pg_row!(adapters__postgresql__postgresql_adapter_prevent_writes__test_doesnt_error_when_a_select_query_is_called_while_preventing_writes, allowed, "SELECT * FROM ar_pw");
pg_row!(adapters__postgresql__postgresql_adapter_prevent_writes__test_doesnt_error_when_a_show_query_is_called_while_preventing_writes, allowed, "SHOW search_path");
pg_row!(adapters__postgresql__postgresql_adapter_prevent_writes__test_doesnt_error_when_a_set_query_is_called_while_preventing_writes, allowed, "SET lock_timeout = 0");
pg_row!(adapters__postgresql__postgresql_adapter_prevent_writes__test_doesnt_error_when_a_read_query_with_leading_chars_is_called_while_preventing_writes, allowed, "/*action:index*/(\n( SELECT * FROM ar_pw ) )");

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter_prevent_writes__test_doesnt_error_when_a_read_query_with_cursors_is_called_while_preventing_writes(
) {
    let _l = PG_LOCK.lock().await;
    let Some(db) = pg().await else { return };
    let out: Result<()> = db
        .transaction(async |tx| {
            let g = tx.preventing_writes();
            for sql in [
                "DECLARE cur_ar CURSOR FOR SELECT * FROM ar_pw",
                "MOVE FORWARD ALL IN cur_ar",
                "FETCH 1 FROM cur_ar",
                "CLOSE cur_ar",
            ] {
                raw::execute(sql).run().on(&g).await?;
            }
            Ok(())
        })
        .await;
    out.unwrap();
    raw::execute("DROP TABLE ar_pw")
        .run()
        .on(&db)
        .await
        .unwrap();
}

// ---- base_prevent_writes_test -----------------------------------------------------------
#[tokio::test]
async fn base_prevent_writes__test_creating_a_record_raises_if_preventing_writes() {
    refused(&sqlite().await, "INSERT INTO ar_pw(name) VALUES ('b')").await;
}
#[tokio::test]
async fn base_prevent_writes__test_updating_a_record_raises_if_preventing_writes() {
    refused(&sqlite().await, "UPDATE ar_pw SET name = 'b'").await;
}
#[tokio::test]
async fn base_prevent_writes__test_deleting_a_record_raises_if_preventing_writes() {
    refused(&sqlite().await, "DELETE FROM ar_pw").await;
}
#[tokio::test]
async fn base_prevent_writes__test_selecting_a_record_does_not_raise_if_preventing_writes() {
    allowed(&sqlite().await, "SELECT * FROM ar_pw").await;
}
#[tokio::test]
async fn base_prevent_writes__test_an_explain_query_does_not_raise_if_preventing_writes() {
    allowed(&sqlite().await, "EXPLAIN SELECT * FROM ar_pw").await;
}
#[tokio::test]
async fn base_prevent_writes__test_an_empty_transaction_does_not_raise_if_preventing_writes() {
    let db = sqlite().await;
    let out: Result<()> = db
        .transaction(async |tx| {
            let _g = tx.preventing_writes();
            Ok(())
        })
        .await;
    out.unwrap();
}
#[tokio::test]
async fn base_prevent_writes__test_preventing_writes_applies_to_all_connections_in_block() {
    // A guard covers every statement issued through it, in or out of a transaction. The typed
    // error carries no SQL text (a documented message divergence from Rails).
    let db = sqlite().await;
    let out: Result<()> = db
        .transaction(async |tx| {
            let g = tx.preventing_writes();
            raw::execute("INSERT INTO ar_pw(name) VALUES ('b')")
                .run()
                .on(&g)
                .await
                .map(|_| ())
        })
        .await;
    assert!(matches!(out, Err(Error::ReadOnly { .. })), "{out:?}");
    let (n,): (i64,) = raw::query("SELECT count(*) FROM ar_pw")
        .one()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(n, 1);
}
#[tokio::test]
async fn base_prevent_writes__test_current_preventing_writes() {
    let db = sqlite().await;
    assert!(!db.is_preventing_writes());
    let g = db.preventing_writes();
    assert!(g.is_preventing_writes());
    assert!(!db.is_preventing_writes());
}

// ---- sqlite3_adapter_test readonly rows -------------------------------------------------
async fn readonly_fixture(tag: &str) -> (scratch::Scratch, String) {
    let dir = scratch::path(format!("ar_pw_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let url = format!("sqlite://{}", dir.join("ro.sqlite3").display());
    let db = Db::connect(&url).await.unwrap();
    raw::execute("CREATE TABLE ar_pw (id INTEGER PRIMARY KEY, name TEXT)")
        .run()
        .on(&db)
        .await
        .unwrap();
    (dir, url)
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_db_is_not_readonly_when_readonly_option_is_false()
{
    let (dir, url) = readonly_fixture("f").await;
    let db = Db::connect_with(ConnectOptions::new(&url).read_only(false))
        .await
        .unwrap();
    raw::execute("INSERT INTO ar_pw(name) VALUES ('x')")
        .run()
        .on(&db)
        .await
        .unwrap();
    let _ = std::fs::remove_dir_all(dir);
}
#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_db_is_not_readonly_when_readonly_option_is_unspecified(
) {
    let (dir, url) = readonly_fixture("u").await;
    let db = Db::connect(&url).await.unwrap();
    raw::execute("INSERT INTO ar_pw(name) VALUES ('x')")
        .run()
        .on(&db)
        .await
        .unwrap();
    let _ = std::fs::remove_dir_all(dir);
}
#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_db_is_readonly_when_readonly_option_is_true() {
    let (dir, url) = readonly_fixture("t").await;
    let db = Db::connect_with(ConnectOptions::new(&url).read_only(true))
        .await
        .unwrap();
    let _: (i64,) = raw::query("SELECT count(*) FROM ar_pw")
        .one()
        .on(&db)
        .await
        .unwrap();
    let out = raw::execute("INSERT INTO ar_pw(name) VALUES ('x')")
        .run()
        .on(&db)
        .await;
    assert!(out.is_err());
    let _ = std::fs::remove_dir_all(dir);
}
#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_writes_are_not_permitted_to_readonly_databases() {
    let (dir, url) = readonly_fixture("w").await;
    let db = Db::connect_with(ConnectOptions::new(&url).read_only(true))
        .await
        .unwrap();
    for sql in [
        "INSERT INTO ar_pw(name) VALUES ('x')",
        "UPDATE ar_pw SET name = 'y'",
        "DELETE FROM ar_pw",
    ] {
        let out = raw::execute(sql).run().on(&db).await;
        // Rails: `StatementInvalid` ("SQLite3::ReadOnlyException"), not `ReadOnlyError`.
        assert!(matches!(out, Err(Error::Database(_))), "{sql}: {out:?}");
    }
    let _ = std::fs::remove_dir_all(dir);
}
