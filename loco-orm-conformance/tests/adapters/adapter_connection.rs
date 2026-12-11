//! `adapter_test.rb` reconnect rows (D2920): `disconnect!`, `reconnect!`, `verify!` and `active?` on a held
//! `Connection`. Rails reaches the connection through the lease; loco-orm takes it with `Db::acquire`, so the same
//! behaviour is observed on the explicit handle.
use loco_orm::raw;
use loco_orm_conformance::oracle::rails_skipped;
use loco_orm_conformance::prelude::*;
use std::time::Duration;

/// Rails `remote_disconnect`: end the server backend of `conn` from another connection.
async fn remote_disconnect(db: &loco_orm::Db, conn: &loco_orm::Connection) {
    let pid = raw::query::<(i32,)>("SELECT pg_backend_pid()")
        .one(conn)
        .await
        .unwrap()
        .0;
    raw::query::<(bool,)>("SELECT pg_terminate_backend($1)")
        .bind(pid)
        .one(db)
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
}

#[tokio::test]
async fn adapter__test_reconnect_after_a_disconnect() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&["posts"]).await;
    let conn = cx.db().acquire().await.unwrap();
    conn.disconnect().await;
    check("L570", &!conn.is_active().await);
    conn.reconnect().await.unwrap();
    check("L572", &conn.is_active().await);
}

#[tokio::test]
async fn adapter__test_active_detects_remote_disconnection() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&["posts"]).await;
    let db = cx.db();
    let conn = db.acquire().await.unwrap();
    remote_disconnect(db, &conn).await;
    check("L636", &!conn.is_active().await);
}

#[tokio::test]
async fn adapter__test_verify_restores_after_remote_disconnection() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&["posts"]).await;
    let db = cx.db();
    let conn = db.acquire().await.unwrap();
    remote_disconnect(db, &conn).await;
    conn.verify().await.unwrap();
    check("L642", &conn.is_active().await);
}

#[tokio::test]
async fn adapter__test_reconnect_restores_after_remote_disconnection() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&["posts"]).await;
    let db = cx.db();
    let conn = db.acquire().await.unwrap();
    remote_disconnect(db, &conn).await;
    conn.reconnect().await.unwrap();
    check("L648", &conn.is_active().await);
}

/// `show geqo` (`@connection.query("show geqo").first.first`).
async fn geqo(conn: &loco_orm::Connection) -> String {
    raw::query::<(String,)>("SHOW geqo")
        .one(conn)
        .await
        .unwrap()
        .0
}

async fn set_geqo_off(conn: &loco_orm::Connection) {
    raw::execute("ROLLBACK").run(conn).await.unwrap();
    raw::execute("SET geqo TO off").run(conn).await.unwrap();
}

#[tokio::test]
async fn adapters__postgresql__connection__test_reset() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    let conn = cx.db().acquire().await.unwrap();
    set_geqo_off(&conn).await;
    check("L68", &geqo(&conn).await);
    conn.reset().await.unwrap();
    check("L74", &geqo(&conn).await);
}

#[tokio::test]
async fn adapters__postgresql__connection__test_reset_with_transaction() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    let conn = cx.db().acquire().await.unwrap();
    set_geqo_off(&conn).await;
    check("L83", &geqo(&conn).await);
    raw::execute("BEGIN").run(&conn).await.unwrap();
    conn.reset().await.unwrap();
    check("L90", &geqo(&conn).await);
}

/// A pool whose connections open with `search_path` set to `public, foo` (`schema_search_path: "public,foo"`).
async fn search_path_db() -> loco_orm::Db {
    let url = std::env::var("ORM_PG_URL").expect("ORM_PG_URL");
    loco_orm::Db::connect_with(
        loco_orm::ConnectOptions::new(&url)
            .max_connections(1)
            .schema_search_path(&["public", "foo"]),
    )
    .await
    .unwrap()
}

async fn search_path(conn: &loco_orm::Connection) -> String {
    raw::query::<(String,)>("SHOW search_path")
        .one(conn)
        .await
        .unwrap()
        .0
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_schema_search_path_is_reapplied_after_reconnect(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::isolated(&[]).await;
    let db = search_path_db().await;
    let conn = db.acquire().await.unwrap();
    check("L150", &search_path(&conn).await);
    conn.reconnect().await.unwrap();
    check("L154", &search_path(&conn).await);
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_schema_search_path_is_reapplied_after_reset(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::isolated(&[]).await;
    let db = search_path_db().await;
    let conn = db.acquire().await.unwrap();
    check("L168", &search_path(&conn).await);
    conn.reset().await.unwrap();
    check("L172", &search_path(&conn).await);
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_translate_no_connection_exception_to_not_established(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    let db = cx.db();
    let conn = db.acquire().await.unwrap();
    remote_disconnect(db, &conn).await;
    let r = raw::execute("SELECT 1").run(&conn).await;
    loco_orm_conformance::oracle::check_err("L599", &r);
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_connection_error() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::isolated(&[]).await;
    // `PostgreSQLAdapter.new(host: File::NULL).connect!`: a host that is not a server.
    let r = loco_orm::Db::connect("postgres://orm:orm@%2Fdev%2Fnull/x").await;
    loco_orm_conformance::oracle::check_err("L22", &r.map(|_| ()));
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_bad_connection() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::isolated(&[]).await;
    // The configured database with its name replaced by one that does not exist.
    let url = std::env::var("ORM_PG_URL").expect("ORM_PG_URL");
    let (base, _) = url.rsplit_once('/').unwrap();
    let r = loco_orm::Db::connect(&format!("{base}/should_not_exist-cinco-dog-db")).await;
    loco_orm_conformance::oracle::check_err("L75", &r.map(|_| ()));
}
