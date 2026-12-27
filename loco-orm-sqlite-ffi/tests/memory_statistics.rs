//! The setting is of the process and must come before SQLite's first use, so it has a test binary of
//! its own, with one test.
#![allow(clippy::unwrap_used, reason = "test code")]

use loco_orm_sqlite_ffi::memory::turn_off_statistics;
use sqlx::{Connection, SqliteConnection};

#[tokio::test]
async fn sqlite_does_not_count_its_memory() {
    assert!(turn_off_statistics());
    let mut conn = SqliteConnection::connect("sqlite::memory:").await.unwrap();
    sqlx::query("CREATE TABLE t AS SELECT zeroblob(100000) AS b")
        .execute(&mut conn)
        .await
        .unwrap();
    // SAFETY: it takes nothing and may be called from any thread.
    assert_eq!(unsafe { libsqlite3_sys::sqlite3_memory_used() }, 0);
    assert!(turn_off_statistics(), "the first answer stays");
}
