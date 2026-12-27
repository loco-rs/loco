//! `adapters/postgresql/postgresql_adapter_test.rb`, the `db_warnings_action` rows that a recorded value can show
//! (D2703): an allowlist by message and by SQLSTATE, a notice-level message that is never a warning, a handler that
//! reads the message and level, and a warning that is handled once for the statement that raised it.
//!
//! The three `SQLWarning` rows (D1956 maps it to `Error::Warning`) are here too.
use std::sync::{Arc, Mutex, PoisonError};

use loco_orm::raw;
use loco_orm::warnings::{WarningAction, WarningPolicy};
use loco_orm_conformance::oracle::{
    check_err, check_held, check_match, rails_skipped, unchecked, Dialect as OracleDialect,
};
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
        raw::select_all(WARN)
            .run()
            .on(db)
            .await
            .map(|rows| rows.to_a())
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
        raw::select_all(WARN)
            .run()
            .on(db)
            .await
            .map(|rows| rows.to_a())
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
        raw::select_all("DROP TABLE IF EXISTS non_existent_table")
            .run()
            .on(db)
            .await
            .map(|rows| rows.to_a())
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
        raw::execute(WARN).run().on(db).await.unwrap()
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
        raw::execute(WARN).run().on(db).await.unwrap();
        raw::execute("SELECT 1").run().on(db).await.unwrap();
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
        let failed = raw::execute(WARN_THEN_ERROR).run().on(db).await;
        raw::execute("SELECT 1").run().on(db).await.unwrap();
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

/// An `ActiveRecord::Result`, as `assert_nothing_raised { @connection.exec_query("SELECT 1") }` returns it.
fn result(rows: &raw::ResultSet) -> Value {
    let cells: Vec<Vec<Value>> = rows
        .rows()
        .iter()
        .map(|row| {
            row.iter()
                .map(loco_orm_conformance::ser::Ser::ser)
                .collect()
        })
        .collect();
    json!({ "__result": { "columns": rows.columns(), "rows": cells } })
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_raises_warnings_when_behavior_raise() {
    if rails_skipped() {
        return;
    }
    // L736: `error.connection_pool`, which loco-orm keeps for `Error::Database` only.
    let cx = Cx::new(&[]).await;
    let db = cx.db();
    let r = with_policy(db, WarningPolicy::new(WarningAction::Raise), async {
        raw::execute(WARN).run().on(db).await
    })
    .await;
    check_err("L733", &r);
    check_held(
        "L736",
        &["assert_equal"],
        r.as_ref().err().and_then(loco_orm::Error::connection_pool)
            == Some(db.pool_id(loco_orm::Role::Writing)),
    );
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
        let raised = raw::execute(WARN).run().on(db).await;
        let after = raw::select_all("SELECT 1").run().on(db).await;
        (raised, after)
    })
    .await;
    check_err("L787", &raised);
    check("L791", &result(&after.unwrap()));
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
        let failed = raw::execute(WARN_THEN_ERROR).run().on(db).await;
        let after = raw::select_all("SELECT 1").run().on(db).await;
        (failed, after)
    })
    .await;
    check_err("L815", &failed);
    check_match(
        "L818",
        &failed.unwrap_err().to_string(),
        "PostgreSQL SQL error",
    );
    check("L820", &result(&after.unwrap()));
}

/// A subscriber that keeps the message of every event on target `loco_orm::warning` (what
/// `Rails.error.subscribe` receives for `db_warnings_action = :report`).
struct Reports(Arc<Mutex<Vec<String>>>, Arc<Mutex<Vec<tracing::Level>>>);

struct Message(String);

impl tracing::field::Visit for Message {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        if field.name() == "message" {
            self.0 = format!("{value:?}");
        }
    }
}

impl tracing::Subscriber for Reports {
    fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
        true
    }
    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        tracing::span::Id::from_u64(1)
    }
    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
    fn event(&self, event: &tracing::Event<'_>) {
        if event.metadata().target() == "loco_orm::warning" {
            let mut message = Message(String::new());
            event.record(&mut message);
            self.0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(message.0);
            self.1
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(*event.metadata().level());
        }
    }
    fn enter(&self, _: &tracing::span::Id) {}
    fn exit(&self, _: &tracing::span::Id) {}
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_reports_when_behavior_report() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let db = cx.db();
    let events: Arc<Mutex<Vec<String>>> = Arc::default();
    let guard = tracing::subscriber::set_default(Reports(Arc::clone(&events), Arc::default()));
    with_policy(db, WarningPolicy::new(WarningAction::Report), async {
        raw::execute(WARN).run().on(db).await.unwrap()
    })
    .await;
    drop(guard);
    // `warning_event, * = subscriber.events.first`: the event names its class, `loco_orm::Warning`, and its message.
    let first = events
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .first()
        .cloned()
        .unwrap_or_default();
    check_held(
        "L751",
        &["assert_kind_of"],
        first.starts_with("[loco_orm::Warning] "),
    );
    let message = first
        .trim_start_matches("[loco_orm::Warning] ")
        .split(" (")
        .next()
        .unwrap_or_default()
        .to_owned();
    check("L752", &message);
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_only_warn_on_first_encounter_of_unrecognized_oid(
) {
    if rails_skipped() {
        return;
    }
    // `reset_pool`: a new adapter starts with an empty type map.
    loco_orm::warnings::forget_unknown_oids();
    let cx = Cx::new(&[]).await;
    let db = cx.db();
    let events: Arc<Mutex<Vec<String>>> = Arc::default();
    let guard = tracing::subscriber::set_default(Unknown(Arc::clone(&events)));
    for _ in 0..3 {
        raw::select_all("select 'pg_catalog.pg_class'::regclass")
            .run()
            .on(db)
            .await
            .unwrap();
    }
    drop(guard);
    // What `capture(:stderr)` holds: one line per warning, each ending in a newline.
    let captured: String = events
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .fold(String::new(), |all, line| all + &format!("{line}\n"));
    check_match(
        "L650",
        &captured,
        r"\Aunknown OID \d+: failed to recognize type of 'regclass'\. It will be treated as String\.\n\z",
    );
}

/// A subscriber that keeps the message of every `loco_orm::unknown_oid` event.
struct Unknown(Arc<Mutex<Vec<String>>>);

impl tracing::Subscriber for Unknown {
    fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
        true
    }
    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        tracing::span::Id::from_u64(1)
    }
    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
    fn event(&self, event: &tracing::Event<'_>) {
        if event.metadata().target() == "loco_orm::unknown_oid" {
            let mut message = Message(String::new());
            event.record(&mut message);
            self.0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(message.0);
        }
    }
    fn enter(&self, _: &tracing::span::Id) {}
    fn exit(&self, _: &tracing::span::Id) {}
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_logs_warnings_when_behavior_log() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let db = cx.db();
    let events: Arc<Mutex<Vec<String>>> = Arc::default();
    let levels: Arc<Mutex<Vec<tracing::Level>>> = Arc::default();
    let guard = tracing::subscriber::set_default(Reports(Arc::clone(&events), Arc::clone(&levels)));
    with_policy(db, WarningPolicy::new(WarningAction::Log), async {
        raw::execute(WARN).run().on(db).await.unwrap()
    })
    .await;
    drop(guard);
    // `assert_called_with(logger, :warn, ["[ActiveRecord::SQLWarning] PostgreSQL SQL warning (01000)"])`: the message and
    // the SQLSTATE of the warning, logged once as a warning.
    let logged: Vec<String> = events
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    let called = logged == ["[loco_orm::Warning] PostgreSQL SQL warning (01000)"]
        && levels
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_slice()
            == [tracing::Level::WARN];
    loco_orm_conformance::oracle::check_held("L725", &["assert"], called);
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_ignores_warnings_when_behavior_ignore() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let db = cx.db();
    let events: Arc<Mutex<Vec<String>>> = Arc::default();
    let guard = tracing::subscriber::set_default(Reports(Arc::clone(&events), Arc::default()));
    let rows = with_policy(db, WarningPolicy::new(WarningAction::Ignore), async {
        raw::select_all("do $$ BEGIN RAISE WARNING 'foo'; END; $$")
            .run()
            .on(db)
            .await
            .map(|rows| rows.to_a())
    })
    .await;
    drop(guard);
    let events = events.lock().unwrap_or_else(PoisonError::into_inner);
    // An ignored warning is reported nowhere: `rows` is not the answer when it was.
    check("L715", &events.is_empty().then(|| rows.unwrap()));
    let why = "libpq prints the warning on stderr, from C; loco-orm does not use libpq";
    unchecked("L717", &["assert_match"], why);
}
