//! Session-level advisory locks (D1153): the Rails `connection_test` shape — a lock is taken
//! on a pinned connection, shows in `pg_locks`, releases, and a lock not held releases false.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[path = "w4_support/common.rs"]
mod common;

#[tokio::test]
async fn get_and_release_advisory_lock() {
    let Some(db) = common::pg("d1153_lock").await else {
        return;
    };
    let id: i64 = 5_295_901_941_911_233_559;
    let conn = db.acquire().await.unwrap();
    assert!(raw::try_advisory_lock(&conn, id).await.unwrap());

    // The lock shows in pg_locks as (classid << 32) | objid.
    let (n,): (i64,) = raw::query::<(i64,)>(
        "SELECT count(*) FROM pg_locks WHERE locktype = 'advisory' AND granted \
         AND ((classid::bigint << 32) | objid::bigint) = $1",
    )
    .bind(id)
    .one(&conn)
    .await
    .unwrap();
    assert_eq!(n, 1);

    // A second session cannot take it while it is held.
    let other = db.acquire().await.unwrap();
    assert!(!raw::try_advisory_lock(&other, id).await.unwrap());

    assert!(raw::advisory_unlock(&conn, id).await.unwrap());
    assert!(raw::try_advisory_lock(&other, id).await.unwrap());
    assert!(raw::advisory_unlock(&other, id).await.unwrap());
}

#[tokio::test]
async fn release_non_existent_advisory_lock_is_false() {
    let Some(db) = common::pg("d1153_unheld").await else {
        return;
    };
    let conn = db.acquire().await.unwrap();
    assert!(!raw::advisory_unlock(&conn, 29_618_374).await.unwrap());
}

#[tokio::test]
async fn advisory_locks_are_pg_only() {
    let lite = common::sqlite().await;
    let conn = lite.acquire().await.unwrap();
    assert!(raw::try_advisory_lock(&conn, 1).await.is_err());
}
