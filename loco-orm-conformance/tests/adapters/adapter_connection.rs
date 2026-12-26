//! `adapter_test.rb` reconnect rows (D2920): `disconnect!`, `reconnect!`, `verify!` and `active?` on a held
//! `Connection`. Rails reaches the connection through the lease; loco-orm takes it with `Db::acquire`, so the same
//! behaviour is observed on the explicit handle.
use loco_orm::raw;
use loco_orm_conformance::oracle::{
    check_err, check_held, known_gap, rails_skipped, Dialect as OracleDialect,
    Dialect as TestDialect,
};
use loco_orm_conformance::prelude::*;
use std::time::Duration;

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

/// `AdapterConnectionTest#setup`: the test starts on a live connection.
pub(crate) async fn connected(conn: &loco_orm::Connection) {
    check("L558", &conn.is_active().await);
}

/// `AdapterConnectionTest#teardown`: whatever the test did, `reconnect!` gives a live connection with no transaction.
pub(crate) async fn reconnected(conn: &loco_orm::Connection) {
    conn.reconnect().await.unwrap();
    check("L563", &conn.is_active().await);
    check("L564", &!conn.transaction_open());
    check("L565", &conn.raw_transaction_open().await);
}

#[tokio::test]
async fn adapter__test_reconnect_after_a_disconnect() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&["posts"]).await;
    let conn = cx.db().acquire().await.unwrap();
    connected(&conn).await;
    conn.disconnect().await;
    check("L570", &!conn.is_active().await);
    conn.reconnect().await.unwrap();
    check("L572", &conn.is_active().await);
    reconnected(&conn).await;
}

#[tokio::test]
async fn adapter__test_active_detects_remote_disconnection() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&["posts"]).await;
    let db = cx.db();
    let conn = db.acquire().await.unwrap();
    connected(&conn).await;
    remote_disconnect(db, &conn).await;
    check("L636", &!conn.is_active().await);
    reconnected(&conn).await;
}

#[tokio::test]
async fn adapter__test_verify_restores_after_remote_disconnection() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&["posts"]).await;
    let db = cx.db();
    let conn = db.acquire().await.unwrap();
    connected(&conn).await;
    remote_disconnect(db, &conn).await;
    conn.verify().await.unwrap();
    check("L642", &conn.is_active().await);
    reconnected(&conn).await;
}

#[tokio::test]
async fn adapter__test_reconnect_restores_after_remote_disconnection() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&["posts"]).await;
    let db = cx.db();
    let conn = db.acquire().await.unwrap();
    connected(&conn).await;
    remote_disconnect(db, &conn).await;
    conn.reconnect().await.unwrap();
    check("L648", &conn.is_active().await);
    reconnected(&conn).await;
}

/// `show geqo` (`@connection.query("show geqo").first.first`).
async fn geqo(conn: &loco_orm::Connection) -> String {
    raw::query::<(String,)>("SHOW geqo")
        .one()
        .on(conn)
        .await
        .unwrap()
        .0
}

async fn set_geqo_off(conn: &loco_orm::Connection) {
    raw::execute("ROLLBACK").run().on(conn).await.unwrap();
    raw::execute("SET geqo TO off")
        .run()
        .on(conn)
        .await
        .unwrap();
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
    raw::execute("BEGIN").run().on(&conn).await.unwrap();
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
        .one()
        .on(conn)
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
    let r = raw::execute("SELECT 1").run().on(&conn).await;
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
    let r = r.map(|_| ());
    loco_orm_conformance::oracle::check_err("L22", &r);
    // `assert_kind_of NullPool, error.connection_pool`: the error names no pool.
    loco_orm_conformance::oracle::check_held(
        "L25",
        &["assert_kind_of"],
        r.as_ref()
            .err()
            .is_some_and(|e| e.connection_pool().is_none()),
    );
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

// ---- disconnected_test.rb, standalone_connection_test.rb, pooled_connections_test.rb (D2923)

/// The server backend serving `conn`; SQLite has none.
async fn backend_pid(conn: &loco_orm::Connection) -> Option<i32> {
    if conn.dialect() != loco_orm::Dialect::Postgres {
        return None;
    }
    Some(
        raw::query::<(i32,)>("SELECT pg_backend_pid()")
            .one()
            .on(conn)
            .await
            .unwrap()
            .0,
    )
}

/// `refute @connection.active?`: Rails records `false` on PostgreSQL and `nil` on SQLite.
async fn active_refuted(conn: &loco_orm::Connection) -> Option<bool> {
    let active = conn.is_active().await;
    if conn.dialect() == loco_orm::Dialect::Postgres {
        Some(active)
    } else {
        active.then_some(true)
    }
}

/// A pool of its own (Rails `establish_connection(max_connections:, checkout_timeout:)`).
async fn pool_of(like: &loco_orm::Db, max: u32, timeout: Duration) -> loco_orm::Db {
    let url = if like.dialect() == loco_orm::Dialect::Postgres {
        std::env::var("ORM_PG_URL").expect("ORM_PG_URL")
    } else {
        let dir = std::env::temp_dir().join(format!("loco_orm_pool_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        format!("sqlite://{}/{max}.db?mode=rwc", dir.display())
    };
    loco_orm::Db::connect_with(
        loco_orm::ConnectOptions::new(&url)
            .max_connections(max)
            .acquire_timeout(timeout),
    )
    .await
    .unwrap()
}

#[tokio::test]
async fn disconnected__test_reconnects_to_execute_statements_when_disconnected() {
    if rails_skipped() || known_gap(OracleDialect::Sqlite, "sqlite-disconnect-keeps-connection") {
        return;
    }
    // A file: an in-memory SQLite database goes with its connection.
    let cx = Cx::isolated_file(&["products"]).await;
    let conn = cx.db().acquire().await.unwrap();
    raw::query::<(i64,)>("SELECT count(*) FROM products")
        .one()
        .on(&conn)
        .await
        .unwrap();
    let first = backend_pid(&conn).await;
    // A temporary table lives as long as its connection: it tells the two apart on SQLite too.
    raw::execute("CREATE TEMPORARY TABLE first_connection (id integer)")
        .run()
        .on(&conn)
        .await
        .unwrap();
    conn.disconnect().await;
    // `assert_nil @connection.instance_variable_get(:@raw_connection)`: nothing is connected.
    check("L23", &conn.is_active().await.then_some(true));
    raw::query::<(i64,)>("SELECT count(*) FROM products")
        .one()
        .on(&conn)
        .await
        .unwrap();
    let second = backend_pid(&conn).await;
    let kept = raw::query::<(i64,)>("SELECT count(*) FROM first_connection")
        .one()
        .on(&conn)
        .await;
    // `refute_equal second_connection, first_connection`: Rails compares object ids; here the statement ran on
    // another connection, which has neither the temporary table nor the server backend of the first.
    check_held(
        "L28",
        &["refute_equal"],
        kept.is_err() && (first.is_none() || second != first),
    );
}

#[tokio::test]
async fn connection_adapters__standalone_connection__test_can_query() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    let db = pool_of(cx.db(), 1, Duration::from_secs(5)).await;
    let rows = raw::query::<(i32,)>("SELECT 1")
        .all()
        .on(&db)
        .await
        .unwrap();
    check(
        "L18",
        &rows.into_iter().map(|r| vec![r.0]).collect::<Vec<_>>(),
    );
}

#[tokio::test]
async fn connection_adapters__standalone_connection__test_can_throw_away() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    let db = pool_of(cx.db(), 1, Duration::from_secs(5)).await;
    let conn = db.acquire().await.unwrap();
    conn.disconnect().await;
    check("L35", &active_refuted(&conn).await);
}

#[tokio::test]
async fn connection_adapters__standalone_connection__test_can_close() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    let db = pool_of(cx.db(), 1, Duration::from_secs(5)).await;
    let conn = db.acquire().await.unwrap();
    conn.disconnect().await;
    check("L40", &active_refuted(&conn).await);
}

/// `checkout`, wait, `checkin`: `threads` times in turn on a pool of `max` connections.
#[tokio::test]
async fn pooled_connections__test_pooled_connection_checkin_one() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    let db = pool_of(cx.db(), 1, Duration::from_millis(500)).await;
    let (mut count, mut timed_out) = (0, 0);
    for _ in 0..2 {
        match db.acquire().await {
            Ok(conn) => {
                tokio::time::sleep(Duration::from_millis(100)).await;
                drop(conn);
                count += 1;
            }
            Err(loco_orm::Error::PoolTimeout { .. }) => timed_out += 1,
            Err(e) => panic!("{e:?}"),
        }
    }
    check("L22", &count);
    check("L23", &timed_out);
    check("L24", &db.pool_status().size);
}

#[tokio::test]
async fn pooled_connections__test_pooled_connection_checkin_two() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    let db = pool_of(cx.db(), 2, Duration::from_millis(500)).await;
    let (mut count, mut timed_out) = (0, 0);
    // `lease_connection` keeps the connection for the thread: the first one a loop checks in is the one it takes.
    let mut lease = None;
    for _ in 0..3 {
        match db.acquire().await {
            Ok(conn) => {
                drop(conn);
                count += 1;
                if lease.is_none() {
                    lease = Some(db.acquire().await.unwrap());
                }
            }
            Err(loco_orm::Error::PoolTimeout { .. }) => timed_out += 1,
            Err(e) => panic!("{e:?}"),
        }
    }
    check("L29", &count);
    check("L30", &timed_out);
    check("L31", &db.pool_status().size);
}

// ---- adapter_test.rb: disable_prepared_statements, #active? / #verify! synchronized (D2928)

#[tokio::test]
async fn adapter__test_disable_prepared_statements() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    let like = cx.db();
    let open = || async {
        let url = if like.dialect() == loco_orm::Dialect::Postgres {
            std::env::var("ORM_PG_URL").expect("ORM_PG_URL")
        } else {
            let dir = std::env::temp_dir().join(format!("loco_orm_dp_{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            format!("sqlite://{}/x.db?mode=rwc", dir.display())
        };
        loco_orm::Db::connect_with(loco_orm::ConnectOptions::new(&url).prepared_statements(true))
            .await
            .unwrap()
    };
    let before = open().await.prepared_statements_enabled();
    check("L212", &before);
    loco_orm::set_disable_prepared_statements(true);
    let disabled = open().await.prepared_statements_enabled();
    loco_orm::set_disable_prepared_statements(false);
    check("L216", &!disabled);
}

/// `threads(2, 25) { .. }` three times over one shared connection, all joined. Rails asserts nothing more
/// than that it ends (`pass`). Here: whether every thread ended in time without an error that a
/// disconnected connection does not explain, no thread read an answer that was not its own, and the
/// connection still works.
async fn hammer(conn: std::sync::Arc<loco_orm::Connection>, with_query: bool) -> bool {
    let mut tasks = Vec::new();
    for round in 0..3 {
        if round == 0 && !with_query {
            continue;
        }
        for thread in 0..2 {
            let conn = conn.clone();
            tasks.push(tokio::spawn(async move {
                let mut fine = true;
                for i in 0..25 {
                    match round {
                        0 => {
                            let n = thread * 25 + i;
                            let got = raw::query::<(i32,)>(&format!("SELECT {n}"))
                                .one()
                                .on(&*conn)
                                .await;
                            fine &= match got {
                                Ok(row) => row.0 == n,
                                Err(e) => matches!(e, loco_orm::Error::ConnectionLost { .. }),
                            };
                        }
                        1 => fine &= conn.verify().await.is_ok(),
                        _ => conn.disconnect().await,
                    }
                    tokio::task::yield_now().await;
                }
                fine
            }));
        }
    }
    let joined = tokio::time::timeout(Duration::from_secs(60), async {
        let mut fine = true;
        for t in tasks {
            fine &= t.await.unwrap_or(false);
        }
        fine
    })
    .await
    .unwrap_or(false);
    joined
        && conn.reconnect().await.is_ok()
        && raw::query::<(i32,)>("SELECT 7")
            .one()
            .on(&*conn)
            .await
            .is_ok_and(|row| row.0 == 7)
}

#[tokio::test]
async fn adapter__test_active_is_synchronized() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    let conn = std::sync::Arc::new(cx.db().acquire().await.unwrap());
    loco_orm_conformance::oracle::check_completes(hammer(conn, true).await);
}

#[tokio::test]
async fn adapter__test_verify_is_synchronized() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    let conn = std::sync::Arc::new(cx.db().acquire().await.unwrap());
    loco_orm_conformance::oracle::check_completes(hammer(conn, false).await);
}

// ---- adapter_test.rb: the transaction on a held connection (D2929)

async fn posts_count(conn: &loco_orm::Connection) -> loco_orm::Result<i64> {
    raw::query::<(i64,)>("SELECT count(*) FROM posts")
        .one()
        .on(conn)
        .await
        .map(|r| r.0)
}

#[tokio::test]
async fn adapter__test_materialized_transaction_state_is_reset_after_a_reconnect() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    let conn = cx.db().acquire().await.unwrap();
    connected(&conn).await;
    conn.begin_transaction();
    check("L577", &conn.transaction_open());
    conn.materialize_transactions().await.unwrap();
    check("L579", &conn.raw_transaction_open().await);
    conn.reconnect().await.unwrap();
    check("L581", &!conn.transaction_open());
    check("L582", &conn.raw_transaction_open().await);
    reconnected(&conn).await;
}

#[tokio::test]
async fn adapter__test_materialized_transaction_state_can_be_restored_after_a_reconnect() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    let conn = cx.db().acquire().await.unwrap();
    connected(&conn).await;
    conn.begin_transaction();
    check("L587", &conn.transaction_open());
    conn.materialize_transactions().await.unwrap();
    check("L589", &conn.raw_transaction_open().await);
    conn.reconnect_restoring_transactions().await.unwrap();
    check("L591", &conn.transaction_open());
    check("L592", &conn.raw_transaction_open().await);
    reconnected(&conn).await;
}

#[tokio::test]
async fn adapter__test_materialized_transaction_state_is_reset_after_a_disconnect() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    let conn = cx.db().acquire().await.unwrap();
    connected(&conn).await;
    conn.begin_transaction();
    check("L597", &conn.transaction_open());
    conn.materialize_transactions().await.unwrap();
    check("L599", &conn.raw_transaction_open().await);
    conn.disconnect().await;
    check("L601", &!conn.transaction_open());
    reconnected(&conn).await;
}

#[tokio::test]
async fn adapter__test_unmaterialized_transaction_state_is_reset_after_a_reconnect() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    let conn = cx.db().acquire().await.unwrap();
    connected(&conn).await;
    conn.begin_transaction();
    check("L606", &conn.transaction_open());
    check("L607", &conn.raw_transaction_open().await);
    conn.reconnect().await.unwrap();
    check("L609", &!conn.transaction_open());
    check("L610", &conn.raw_transaction_open().await);
    conn.materialize_transactions().await.unwrap();
    check("L612", &conn.raw_transaction_open().await);
    reconnected(&conn).await;
}

#[tokio::test]
async fn adapter__test_unmaterialized_transaction_state_can_be_restored_after_a_reconnect() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    let conn = cx.db().acquire().await.unwrap();
    connected(&conn).await;
    conn.begin_transaction();
    check("L617", &conn.transaction_open());
    check("L618", &conn.raw_transaction_open().await);
    conn.reconnect_restoring_transactions().await.unwrap();
    check("L620", &conn.transaction_open());
    check("L621", &conn.raw_transaction_open().await);
    conn.materialize_transactions().await.unwrap();
    check("L623", &conn.raw_transaction_open().await);
    reconnected(&conn).await;
}

#[tokio::test]
async fn adapter__test_unmaterialized_transaction_state_is_reset_after_a_disconnect() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    let conn = cx.db().acquire().await.unwrap();
    connected(&conn).await;
    conn.begin_transaction();
    check("L628", &conn.transaction_open());
    check("L629", &conn.raw_transaction_open().await);
    conn.disconnect().await;
    check("L631", &!conn.transaction_open());
    reconnected(&conn).await;
}

#[tokio::test]
async fn adapter__test_transaction_restores_after_remote_disconnection() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&["posts", "authors", "author_addresses"]).await;
    let db = cx.db();
    let conn = db.acquire().await.unwrap();
    connected(&conn).await;
    remote_disconnect(db, &conn).await;
    conn.transaction(async |c| posts_count(c).await)
        .await
        .unwrap();
    check("L817", &conn.is_active().await);
    reconnected(&conn).await;
}

#[tokio::test]
async fn adapter__test_active_transaction_is_restored_after_remote_disconnection() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&["posts", "authors", "author_addresses"]).await;
    let db = cx.db();
    let conn = db.acquire().await.unwrap();
    connected(&conn).await;
    check("L821", &posts_count(&conn).await.unwrap());
    conn.transaction(async |c| {
        c.materialize_transactions().await?;
        remote_disconnect(db, c).await;
        // Regular queries are not retryable: a direct verify is what restores the transaction.
        c.verify().await?;
        raw::execute("DELETE FROM posts").run().on(c).await?;
        check("L833", &posts_count(c).await?);
        // `raise ActiveRecord::Rollback`
        c.rollback_transaction().await
    })
    .await
    .unwrap();
    check("L840", &posts_count(&conn).await.unwrap());
    reconnected(&conn).await;
}

#[tokio::test]
async fn adapter__test_dirty_transaction_cannot_be_restored_after_remote_disconnection() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&["posts", "authors", "author_addresses"]).await;
    let db = cx.db();
    let conn = db.acquire().await.unwrap();
    connected(&conn).await;
    let invocations = std::cell::Cell::new(0);
    let r = conn
        .transaction(async |c| {
            invocations.set(invocations.get() + 1);
            raw::execute("DELETE FROM posts").run().on(c).await?;
            remote_disconnect(db, c).await;
            posts_count(c).await
        })
        .await;
    check_err("L845", &r);
    // The whole transaction block is not retried.
    check("L854", &invocations.get());
    // After the outermost transaction block failed, the connection is ready to reconnect on next use.
    check("L858", &!conn.is_active().await);
    check("L859", &posts_count(&conn).await.unwrap());
    reconnected(&conn).await;
}

/// The version Rails records: PostgreSQL's `server_version_num`; on SQLite an adapter `Version` object, opaque.
struct DbVersion(loco_orm::Dialect, u32);

impl loco_orm_conformance::ser::Ser for DbVersion {
    fn ser(&self) -> serde_json::Value {
        if self.0 == loco_orm::Dialect::Postgres {
            serde_json::json!(self.1)
        } else {
            serde_json::json!({
                "__opaque": "ActiveRecord::ConnectionAdapters::AbstractAdapter::Version"
            })
        }
    }
}

#[tokio::test]
async fn connection_adapters__standalone_connection__test_database_version_with_null_pool() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    let db = pool_of(cx.db(), 1, Duration::from_secs(5)).await;
    let v = db.schema().database_version().await.unwrap();
    if db.dialect() == loco_orm::Dialect::Postgres {
        // The block's value is the server's own version number, which depends on the server the trace was
        // recorded on; what the call must do is answer with the number the server reports.
        let reported = raw::select_all("SHOW server_version_num")
            .run()
            .on(cx.db())
            .await
            .ok()
            .and_then(|r| match r.rows().first().and_then(|row| row.first()) {
                Some(raw::Cast::Text(text)) => text.parse::<u32>().ok(),
                _ => None,
            });
        loco_orm_conformance::oracle::check_held(
            "L22",
            &["assert_nothing_raised"],
            reported == Some(v),
        );
    } else {
        // `assert_nothing_raised { @connection.database_version }`: the version of the connection is read, and it is one.
        loco_orm_conformance::oracle::check_held("L22", &["assert_nothing_raised"], v > 0);
    }
}

/// The rows of a result as integers (`[[1]]`).
fn rows_of_ints(result: &raw::ResultSet) -> Vec<Vec<i64>> {
    result
        .rows()
        .iter()
        .map(|row| {
            row.iter()
                .map(|cell| match cell {
                    raw::Cast::Int(n) => *n,
                    _ => -1,
                })
                .collect()
        })
        .collect()
}

/// A pool of the suite's database whose connections run `configure_connection`, opened lazily so the first
/// connection is made by the first query (Rails `connection_pool.send(:new_connection)` does not connect).
async fn configured(
    cx: &Cx,
    armed: std::sync::Arc<std::sync::atomic::AtomicBool>,
    hook: impl Fn() -> Option<std::time::Duration> + Send + Sync + 'static,
    fail: std::sync::Arc<std::sync::Mutex<Vec<loco_orm::Error>>>,
) -> loco_orm::Db {
    let url = if cx.db().dialect() == loco_orm::Dialect::Postgres {
        std::env::var("ORM_PG_URL").expect("ORM_PG_URL")
    } else {
        let path = std::env::temp_dir().join(format!("loco_orm_cc_{}.db", std::process::id()));
        format!("sqlite://{}?mode=rwc", path.display())
    };
    let hook = std::sync::Arc::new(hook);
    loco_orm::Db::connect_with(
        loco_orm::ConnectOptions::new(&url)
            .max_connections(1)
            .configure_connection(move || {
                let armed = armed.clone();
                let hook = hook.clone();
                let fail = fail.clone();
                async move {
                    if !armed.load(std::sync::atomic::Ordering::SeqCst) {
                        return Ok(());
                    }
                    if let Some(sleep) = hook() {
                        tokio::time::sleep(sleep).await;
                    }
                    let next = fail.lock().unwrap().pop();
                    next.map_or(Ok(()), Err)
                }
            }),
    )
    .await
    .unwrap()
}

#[tokio::test]
async fn adapter__test_disconnect_and_recover_on_configure_connection_failure() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    if rails_skipped() {
        return;
    }
    // A statement on a connection whose `reconnect` failed panics on SQLite.
    if known_gap(TestDialect::Sqlite, "sqlite-query-after-failed-reconnect") {
        return;
    }
    let cx = Cx::isolated(&["posts"]).await;
    let held = cx.db().acquire().await.unwrap();
    connected(&held).await;
    let armed = Arc::new(AtomicBool::new(false));
    let failures = Arc::new(Mutex::new(vec![
        loco_orm::Error::ConnectionLost {
            phase: loco_orm::error::Phase::BeforeSend,
        },
        loco_orm::Error::ConnectionLost {
            phase: loco_orm::error::Phase::BeforeSend,
        },
    ]));
    let db = configured(&cx, armed.clone(), || None, failures.clone()).await;
    let conn = db.acquire().await.unwrap();
    armed.store(true, Ordering::SeqCst);
    // `exec_query` connects first and tries a failed connect once more (`connection_retries: 1`): both failures are
    // used up by the one call, and it raises the second.
    conn.disconnect().await;
    let failed = db
        .with_raw_connection(Some(loco_orm::Retry::times(1)), || conn.reconnect())
        .await;
    check_err("L922", &failed);
    // The next query connects, configures and runs: one call, no loop.
    let again = raw::select_all("SELECT 1").run().on(&conn).await;
    check("L926", &again.ok().map(|r| rows_of_ints(&r)));
    check(
        "L927",
        &failures
            .lock()
            .unwrap()
            .iter()
            .map(loco_orm::Error::label)
            .collect::<Vec<_>>(),
    );
    reconnected(&held).await;
}

#[tokio::test]
async fn adapter__test_disconnect_and_recover_on_configure_connection_timeout() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    if rails_skipped() {
        return;
    }
    // A statement on a connection whose `reconnect` failed panics on SQLite.
    if known_gap(TestDialect::Sqlite, "sqlite-query-after-failed-reconnect") {
        return;
    }
    let cx = Cx::isolated(&["posts"]).await;
    let held = cx.db().acquire().await.unwrap();
    connected(&held).await;
    let armed = Arc::new(AtomicBool::new(false));
    let slow = Arc::new(Mutex::new(vec![Duration::from_secs(5)]));
    let slow_hook = slow.clone();
    let db = configured(
        &cx,
        armed.clone(),
        move || slow_hook.lock().unwrap().pop(),
        Arc::default(),
    )
    .await;
    let conn = db.acquire().await.unwrap();
    armed.store(true, Ordering::SeqCst);
    conn.disconnect().await;
    // `Timeout.timeout(0.2) { connection.exec_query("SELECT 1") }`: connecting runs the slow
    // `configure_connection`, which outlasts it.
    let timed_out = tokio::time::timeout(Duration::from_millis(200), conn.reconnect())
        .await
        .is_err();
    loco_orm_conformance::oracle::check_held("L943", &["assert_raises"], timed_out);
    let again = raw::select_all("SELECT 1").run().on(&conn).await;
    check("L949", &again.ok().map(|r| rows_of_ints(&r)));
    check(
        "L950",
        &slow
            .lock()
            .unwrap()
            .iter()
            .map(|d| u64::try_from(d.as_millis()).unwrap())
            .collect::<Vec<_>>(),
    );
    reconnected(&held).await;
}
