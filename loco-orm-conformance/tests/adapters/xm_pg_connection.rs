//! `adapters/postgresql/connection_test.rb` (D3203): session variables from the connection options,
//! `verify!` after a server-side disconnect, and the advisory lock. PostgreSQL only: Rails runs
//! the file on PostgreSQL alone, so the other dialect is a Rails skip.
use loco_orm::prelude::*;
use loco_orm::sql::{select, val};
use loco_orm::{pg, raw, ConnectOptions, Db, SessionValue};
use loco_orm_conformance::oracle::rails_skipped;
use loco_orm_conformance::prelude::*;

fn url() -> String {
    std::env::var("ORM_PG_URL").expect("oracle: ORM_DIALECT=postgres needs ORM_PG_URL")
}

/// `ActiveRecord::Base.establish_connection(config.deep_merge(variables: { name => value }))`.
async fn connect_with(name: &str, value: SessionValue) -> loco_orm::Result<Db> {
    Db::connect_with(ConnectOptions::new(url()).session_variable(name, value)).await
}

/// `exec_query("SHOW <name>").rows`.
async fn show_rows(db: &Db, name: &str) -> Vec<Vec<String>> {
    raw::query::<(String,)>(&format!("SHOW {name}"))
        .all()
        .on(db)
        .await
        .unwrap()
        .into_iter()
        .map(|(v,)| vec![v])
        .collect()
}

/// `connection.active?`: a statement runs.
async fn active(conn: &loco_orm::Connection) -> bool {
    raw::query::<(i64,)>("SELECT 1")
        .one()
        .on(conn)
        .await
        .is_ok()
}

#[tokio::test]
async fn adapters__postgresql__connection__test_reconnection_after_actual_disconnection_with_verify(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = Db::connect(&url()).await.unwrap();
    let conn = db.acquire().await.unwrap();
    check("L153", &active(&conn).await);
    // `cause_server_side_disconnect`: begin, `idle_in_transaction_session_timeout = '10ms'`, wait.
    raw::execute("BEGIN").run().on(&conn).await.unwrap();
    raw::execute("SET idle_in_transaction_session_timeout = '10ms'")
        .run()
        .on(&conn)
        .await
        .unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    conn.verify().await.unwrap();
    check("L156", &active(&conn).await);
}

#[tokio::test]
async fn adapters__postgresql__connection__test_set_session_variable_true() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = connect_with("debug_print_plan", SessionValue::On)
        .await
        .unwrap();
    check("L166", &show_rows(&db, "DEBUG_PRINT_PLAN").await);
}

#[tokio::test]
async fn adapters__postgresql__connection__test_set_session_variable_false() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = connect_with("debug_print_plan", SessionValue::Off)
        .await
        .unwrap();
    check("L174", &show_rows(&db, "DEBUG_PRINT_PLAN").await);
}

#[tokio::test]
async fn adapters__postgresql__connection__test_set_session_variable_nil() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // `assert_nothing_raised { establish_connection(variables: { debug_print_plan: nil }) }`.
    loco_orm_conformance::oracle::check_holds(
        "L181",
        connect_with("debug_print_plan", SessionValue::Unset)
            .await
            .is_ok(),
    );
}

#[tokio::test]
async fn adapters__postgresql__connection__test_set_session_variable_default() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    loco_orm_conformance::oracle::check_holds(
        "L190",
        connect_with("debug_print_plan", SessionValue::Default)
            .await
            .is_ok(),
    );
}

#[tokio::test]
async fn adapters__postgresql__connection__test_set_session_timezone() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = connect_with("timezone", SessionValue::text("America/New_York"))
        .await
        .unwrap();
    let zone = show_rows(&db, "TIME ZONE").await.remove(0).remove(0);
    check("L199", &zone);
}

const LOCK_ID: i64 = 5_295_901_941_911_233_559;
const FAKE_LOCK_ID: i64 = 2_940_075_057_017_742_022;

/// `list_advisory_locks`: `[locktype, lock_id]` of every advisory lock of the server.
async fn advisory_locks(conn: &loco_orm::Connection) -> Vec<(String, i64)> {
    raw::query::<(String, i64)>(
        "SELECT locktype, (classid::bigint << 32) | objid::bigint AS lock_id \
         FROM pg_locks WHERE locktype = 'advisory'",
    )
    .all()
    .on(conn)
    .await
    .unwrap()
}

#[tokio::test]
async fn adapters__postgresql__connection__test_get_and_release_advisory_lock() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = Db::connect(&url()).await.unwrap();
    let conn = db.acquire().await.unwrap();
    let (got,) = select((pg::try_advisory_lock(val(LOCK_ID)),))
        .one()
        .on(&conn)
        .await
        .unwrap();
    check("L213", &got);
    let held = advisory_locks(&conn)
        .await
        .into_iter()
        .find(|(_, id)| *id == LOCK_ID);
    check("L216", &held);
    let (released,) = select((pg::advisory_unlock(val(LOCK_ID)),))
        .one()
        .on(&conn)
        .await
        .unwrap();
    check("L220", &released);
    let left: Vec<(String, i64)> = advisory_locks(&conn)
        .await
        .into_iter()
        .filter(|(_, id)| *id == LOCK_ID)
        .collect();
    check("L223", &left);
}

#[tokio::test]
async fn adapters__postgresql__connection__test_release_non_existent_advisory_lock() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = Db::connect(&url()).await.unwrap();
    let conn = db.acquire().await.unwrap();
    let (released,) = select((pg::advisory_unlock(val(FAKE_LOCK_ID)),))
        .one()
        .on(&conn)
        .await
        .unwrap();
    check("L231", &released);
}
