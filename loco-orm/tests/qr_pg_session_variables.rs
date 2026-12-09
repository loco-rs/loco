//! Rails `PostgresqlConnectionTest` session-variable and advisory-lock rows
//! (`test_set_session_variable_*`, `test_set_session_timezone`, `test_get_and_release_advisory_lock`,
//! `test_release_non_existent_advisory_lock`).
#[path = "w4_support/common.rs"]
mod common;

use loco_orm::raw;
use loco_orm::{ConnectOptions, Db, Error, SessionVariable};

fn url() -> Option<String> {
    std::env::var("ORM_PG_URL").ok()
}

async fn show(db: &Db, name: &str) -> String {
    raw::query::<(String,)>(&format!("SHOW {name}"))
        .one(db)
        .await
        .expect("show")
        .0
}

async fn connect(name: &str, v: SessionVariable) -> Option<Db> {
    let url = url()?;
    Some(
        Db::connect_with(ConnectOptions::new(url).session_variable(name, v))
            .await
            .expect("connect"),
    )
}

#[tokio::test]
async fn test_set_session_variable_true() {
    let Some(db) = connect("debug_print_plan", SessionVariable::On).await else {
        return;
    };
    assert_eq!(show(&db, "DEBUG_PRINT_PLAN").await, "on");
}

#[tokio::test]
async fn test_set_session_variable_false() {
    let Some(db) = connect("debug_print_plan", SessionVariable::Off).await else {
        return;
    };
    assert_eq!(show(&db, "DEBUG_PRINT_PLAN").await, "off");
}

#[tokio::test]
async fn test_set_session_variable_nil() {
    let Some(db) = connect("debug_print_plan", SessionVariable::Unset).await else {
        return;
    };
    assert_eq!(show(&db, "DEBUG_PRINT_PLAN").await, "off");
}

#[tokio::test]
async fn test_set_session_variable_default() {
    let Some(db) = connect("debug_print_plan", SessionVariable::Default).await else {
        return;
    };
    assert_eq!(show(&db, "DEBUG_PRINT_PLAN").await, "off");
}

#[tokio::test]
async fn test_set_session_timezone() {
    let Some(db) = connect(
        "timezone",
        SessionVariable::Value("America/New_York".into()),
    )
    .await
    else {
        return;
    };
    assert_eq!(show(&db, "TIME ZONE").await, "America/New_York");
}

#[tokio::test]
async fn session_variable_is_pg_only_and_validated() {
    let err = Db::connect_with(
        ConnectOptions::new("sqlite::memory:").session_variable("x", SessionVariable::On),
    )
    .await
    .err()
    .expect("sqlite refuses");
    assert!(matches!(
        err,
        Error::Unsupported {
            feature: "session_variable",
            ..
        }
    ));
    if let Some(url) = url() {
        let err = Db::connect_with(
            ConnectOptions::new(url).session_variable("x; DROP", SessionVariable::On),
        )
        .await
        .err()
        .expect("bad name");
        assert!(matches!(err, Error::Configuration(_)));
    }
}

const KEY: i64 = 5_295_901_941_911_233_559;

#[tokio::test]
async fn test_get_and_release_advisory_lock() {
    let Some(url) = url() else { return };
    let db = Db::connect(&url).await.expect("connect");
    let conn = db.acquire().await.expect("acquire");
    assert!(conn.advisory_lock(KEY).await.expect("lock"));
    let (n,) = raw::query::<(i64,)>(
        "SELECT count(*) FROM pg_locks WHERE locktype = 'advisory' AND pid = pg_backend_pid() AND granted",
    )
    .one(&conn)
    .await
    .expect("pg_locks");
    assert!(n >= 1);
    // a second session cannot take it
    let other = db.acquire().await.expect("acquire");
    assert!(!other.advisory_lock(KEY).await.expect("try"));
    assert!(conn.release_advisory_lock(KEY).await.expect("release"));
}

#[tokio::test]
async fn test_release_non_existent_advisory_lock() {
    let Some(url) = url() else { return };
    let db = Db::connect(&url).await.expect("connect");
    let conn = db.acquire().await.expect("acquire");
    assert!(!conn.release_advisory_lock(KEY).await.expect("release"));
}
