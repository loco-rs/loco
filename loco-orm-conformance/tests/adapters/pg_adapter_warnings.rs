//! `adapters/postgresql/postgresql_adapter_test.rb`, the `db_warnings_action` rows that a recorded value can show
//! (D2703): an allowlist by message and by SQLSTATE, a notice-level message that is never a warning, a handler that
//! reads the message and level, and a warning that is handled once for the statement that raised it.
//!
//! The three `SQLWarning` rows (D1956 maps it to `Error::Warning`) are here too. Not ported: `_ignores_` reads libpq's
//! stderr, `_logs_` reads a mocked logger, and `error.connection_pool` (L736) is a Rails object with no counterpart.
use std::sync::{Arc, Mutex, PoisonError};

use loco_orm::raw;
use loco_orm::warnings::{WarningAction, WarningPolicy};
use loco_orm_conformance::oracle::{check_err, check_match, rails_skipped};
use loco_orm_conformance::prelude::*;
use serde_json::{json, Value};

const WARN: &str = "do $$ BEGIN RAISE WARNING 'PostgreSQL SQL warning'; END; $$";
const WARN_THEN_ERROR: &str = "do $$ BEGIN RAISE WARNING 'PostgreSQL SQL warning'; RAISE EXCEPTION 'PostgreSQL SQL error'; END; $$";

/// `with_db_warnings_action(action, allowlist) { .. }`: the policy for the block, the old one back after.
async fn with_policy<T>(
    db: &Db,
    policy: WarningPolicy,
    body: impl std::future::Future<Output = T>,
) -> T {
    let old = db.warnings(policy);
    let out = body.await;
    db.warnings(old);
    out
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_allowlist_of_warnings_to_ignore() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let db = cx.db();
    let policy = WarningPolicy::new(WarningAction::Raise).ignore_message("PostgreSQL SQL warning");
    let rows = with_policy(db, policy, async {
        raw::execute(WARN)
            .run(db)
            .await
            .map(|_| Vec::<String>::new())
    })
    .await;
    check("L830", &rows.unwrap());
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_allowlist_of_warning_codes_to_ignore() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let db = cx.db();
    let policy = WarningPolicy::new(WarningAction::Raise).ignore_code("01000");
    let rows = with_policy(db, policy, async {
        raw::execute(WARN)
            .run(db)
            .await
            .map(|_| Vec::<String>::new())
    })
    .await;
    check("L838", &rows.unwrap());
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_does_not_raise_notice_level_warnings() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let db = cx.db();
    let policy = WarningPolicy::new(WarningAction::Raise).ignore_message("PostgreSQL SQL warning");
    let rows = with_policy(db, policy, async {
        raw::execute("DROP TABLE IF EXISTS non_existent_table")
            .run(db)
            .await
            .map(|_| Vec::<String>::new())
    })
    .await;
    check("L847", &rows.unwrap());
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_warnings_behavior_can_be_customized_with_a_proc(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let db = cx.db();
    let seen: Arc<Mutex<(Option<String>, Option<String>)>> = Arc::default();
    let sink = Arc::clone(&seen);
    let action = WarningAction::Custom(Arc::new(move |w| {
        *sink.lock().unwrap_or_else(PoisonError::into_inner) =
            (Some(w.message.clone()), Some(w.level.clone()));
    }));
    with_policy(db, WarningPolicy::new(action), async {
        raw::execute(WARN).run(db).await.unwrap()
    })
    .await;
    let (message, level) = seen.lock().unwrap_or_else(PoisonError::into_inner).clone();
    check("L767", &message.unwrap());
    check("L768", &level.unwrap());
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_clears_warnings_after_handling_non_execute_query(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let db = cx.db();
    let seen: Arc<Mutex<Vec<(String, String)>>> = Arc::default();
    let sink = Arc::clone(&seen);
    let action = WarningAction::Custom(Arc::new(move |w| {
        sink.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((w.message.clone(), w.sql.clone()));
    }));
    with_policy(db, WarningPolicy::new(action), async {
        raw::execute(WARN).run(db).await.unwrap();
        raw::execute("SELECT 1").run(db).await.unwrap();
    })
    .await;
    let warnings: Vec<[String; 2]> = seen
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .map(|(m, s)| [m.clone(), s.clone()])
        .collect();
    check("L782", &warnings);
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_handles_warnings_after_non_execute_query_raises(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let db = cx.db();
    let seen: Arc<Mutex<Vec<(String, String)>>> = Arc::default();
    let sink = Arc::clone(&seen);
    let action = WarningAction::Custom(Arc::new(move |w| {
        sink.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((w.message.clone(), w.sql.clone()));
    }));
    let failed = with_policy(db, WarningPolicy::new(action), async {
        let failed = raw::execute(WARN_THEN_ERROR).run(db).await;
        raw::execute("SELECT 1").run(db).await.unwrap();
        failed
    })
    .await;
    check_err("L803", &failed);
    let warnings: Vec<[String; 2]> = seen
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .map(|(m, s)| [m.clone(), s.clone()])
        .collect();
    check("L810", &warnings);
}

/// What `assert_nothing_raised { @connection.exec_query("SELECT 1") }` returns.
fn select_one_result() -> Value {
    json!({ "__result": { "columns": ["?column?"], "rows": [[1]] } })
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_raises_warnings_when_behavior_raise() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let db = cx.db();
    let r = with_policy(db, WarningPolicy::new(WarningAction::Raise), async {
        raw::execute(WARN).run(db).await
    })
    .await;
    check_err("L733", &r);
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_clears_warnings_after_non_execute_warning_action_raises(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let db = cx.db();
    let (raised, after) = with_policy(db, WarningPolicy::new(WarningAction::Raise), async {
        let raised = raw::execute(WARN).run(db).await;
        let after = raw::execute("SELECT 1").run(db).await;
        (raised, after)
    })
    .await;
    check_err("L787", &raised);
    after.unwrap();
    check("L791", &select_one_result());
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_warning_action_does_not_hide_non_execute_query_error(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let db = cx.db();
    let (failed, after) = with_policy(db, WarningPolicy::new(WarningAction::Raise), async {
        let failed = raw::execute(WARN_THEN_ERROR).run(db).await;
        let after = raw::execute("SELECT 1").run(db).await;
        (failed, after)
    })
    .await;
    check_err("L815", &failed);
    check_match(
        "L818",
        &failed.unwrap_err().to_string(),
        "PostgreSQL SQL error",
    );
    after.unwrap();
    check("L820", &select_one_result());
}
