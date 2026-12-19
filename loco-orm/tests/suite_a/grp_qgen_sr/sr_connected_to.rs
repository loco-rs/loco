//! `connected_to(role:)` (unit SR, D1652): Rails `connection_swapping_nested_test` reading and
//! writing roles. The reading role goes to the replica pool; neither role is `Primary`, so a
//! typed write through a `RoleDb` does not compile. SQLite (the routing is dialect-independent).
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::scratch;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{ConnectOptions, Role};

#[model(table_name = "sr_role_notes")]
pub struct Note {
    pub id: Id<Note>,
    pub body: String,
}

/// Primary holds one row, the replica two: the role decides which pool answers.
async fn routes(primary: &str, replica: &str, ddl: &[&str]) {
    for url in [primary, replica] {
        let db = Db::connect(url).await.unwrap();
        for s in ddl {
            raw::execute(s).run().on(&db).await.unwrap();
        }
        Note::new()
            .set(Note::body, "a")
            .create()
            .on(&db)
            .await
            .unwrap();
        if url == replica {
            Note::new()
                .set(Note::body, "b")
                .create()
                .on(&db)
                .await
                .unwrap();
        }
        db.close().await;
    }
    let db = Db::connect_with(ConnectOptions::new(primary).replica_url(replica))
        .await
        .unwrap();
    let writing = db.connected_to(Role::Writing);
    assert_eq!(writing.role(), Role::Writing);
    assert_eq!(Note::query().count().on(&writing).await.unwrap(), 1);
    let reading = db.connected_to(Role::Reading);
    assert_eq!(reading.role(), Role::Reading);
    assert_eq!(Note::query().count().on(&reading).await.unwrap(), 2);
    db.close().await;
}

#[tokio::test]
async fn sqlite_roles() {
    let p = scratch::path(format!("sr_role_p_{}.db", std::process::id()));
    let r = scratch::path(format!("sr_role_r_{}.db", std::process::id()));
    routes(
        &format!("sqlite://{}?mode=rwc", p.display()),
        &format!("sqlite://{}?mode=rwc", r.display()),
        &["CREATE TABLE sr_role_notes (id INTEGER PRIMARY KEY AUTOINCREMENT, body TEXT NOT NULL)"],
    )
    .await;
    std::fs::remove_file(p).ok();
    std::fs::remove_file(r).ok();
}

#[tokio::test]
async fn reading_without_a_replica_uses_the_primary() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    raw::execute(
        "CREATE TABLE sr_role_notes (id INTEGER PRIMARY KEY AUTOINCREMENT, body TEXT NOT NULL)",
    )
    .run()
    .on(&db)
    .await
    .unwrap();
    Note::new()
        .set(Note::body, "a")
        .create()
        .on(&db)
        .await
        .unwrap();
    let reading = db.connected_to(Role::Reading);
    assert_eq!(Note::query().count().on(&reading).await.unwrap(), 1);
}
