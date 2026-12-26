//! `adapter_test.rb`, the connection-verification rows (unit XB, D2151): a held `Connection` is trusted when it was
//! verified or used within `VERIFY_TIMEOUT`; otherwise it is checked before a statement that cannot be retried.
//! PostgreSQL only: the server can end a backend there (`remote_disconnect`).
#![allow(non_snake_case)]

use std::time::Duration;

use crate::adapter_connection::{connected, reconnected};
use loco_orm_conformance::models::Post;
use loco_orm_conformance::oracle::{check_err, check_held, rails_skipped};
use loco_orm_conformance::prelude::*;

/// Rails `remote_disconnect`: end the server backend of `conn` from another connection.
async fn remote_disconnect(db: &loco_orm::Db, conn: &loco_orm::Connection) {
    let pid = raw::query::<(i32,)>("SELECT pg_backend_pid()")
        .one()
        .on(conn)
        .await
        .unwrap()
        .0;
    raw::query::<(bool,)>("SELECT pg_terminate_backend($1)")
        .bind(pid)
        .one()
        .on(db)
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
}

#[tokio::test]
async fn adapter__test_querying_a_clean_long_failed_connection_restores_and_succeeds() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&["posts"]).await;
    let db = cx.db();
    let conn = db.acquire().await.unwrap();
    connected(&conn).await;
    remote_disconnect(db, &conn).await;
    conn.clean();
    conn.set_last_activity_ago(Duration::from_secs(300));
    check("L660", &!conn.is_active().await);
    // `Post.delete_all`: not verified since checkout and not used lately, so the connection is checked first.
    Post::query()
        .all_rows()
        .delete_all()
        .on(&conn)
        .await
        .unwrap();
    check("L667", &conn.is_active().await);
    reconnected(&conn).await;
}

#[tokio::test]
async fn adapter__test_querying_a_clean_recently_used_but_now_failed_connection_skips_verification()
{
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&["posts"]).await;
    let db = cx.db();
    let conn = db.acquire().await.unwrap();
    connected(&conn).await;
    remote_disconnect(db, &conn).await;
    conn.clean();
    check("L676", &!conn.is_active().await);
    // Used within the verify timeout, so believed good: the statement runs, and fails.
    let r = Post::query().all_rows().delete_all().on(&conn).await;
    check_err("L681", &r);
    reconnected(&conn).await;
}

#[tokio::test]
async fn adapter__test_a_non_standarderror_interrupt_marks_the_connection_for_re_verification() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    let db = cx.db();
    let conn = db.acquire().await.unwrap();
    connected(&conn).await;
    raw::execute("SELECT 1").run().on(&conn).await.unwrap();
    // A statement future dropped half way (a cancelled task, Rails' non-`StandardError`).
    // (`pg_sleep` does not exist on SQLite: a long recursive count stands in there.)
    let sleep = if matches!(
        loco_orm_conformance::oracle::Dialect::current(),
        loco_orm_conformance::oracle::Dialect::Postgres
    ) {
        "SELECT pg_sleep(5)"
    } else {
        "WITH RECURSIVE c(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM c WHERE x < 50000000) SELECT count(*) FROM c"
    };
    let mut slow = Box::pin(raw::execute(sleep).run().on(&conn).into_future());
    let polled =
        std::future::poll_fn(|cx| std::task::Poll::Ready(slow.as_mut().poll(cx).is_pending()));
    let interrupted = polled.await;
    drop(slow);
    check_held("L691", &["assert_raises"], interrupted);
    check("L699", &!conn.is_verified());
    check("L700", &conn.seconds_since_last_activity());
    reconnected(&conn).await;
}

#[tokio::test]
async fn adapter__test_quoting_a_string_on_a_clean_failed_connection_will_not_prevent_reconnecting()
{
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&["posts"]).await;
    let db = cx.db();
    let conn = db.acquire().await.unwrap();
    connected(&conn).await;
    remote_disconnect(db, &conn).await;
    conn.clean();
    conn.set_last_activity_ago(Duration::from_secs(300));
    check("L712", &!conn.is_active().await);
    // `Post.lease_connection.quote_string("")`: text work, which sends nothing.
    let _quoted = raw::quoting::quote_string("");
    Post::query()
        .all_rows()
        .delete_all()
        .on(&conn)
        .await
        .unwrap();
    check("L723", &conn.is_active().await);
    reconnected(&conn).await;
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_connection_no_db() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // `SQLite3Adapter.new({})`: a configuration with no database. A URL that names none is refused.
    let connected = loco_orm::Db::connect("sqlite:").await;
    check_err("L129", &connected.map(|_| ()));
}
