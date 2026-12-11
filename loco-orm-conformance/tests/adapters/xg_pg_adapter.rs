//! `adapters/postgresql/postgresql_adapter_test.rb`, the rows the other adapter files left (D2631): a warning under the
//! `ignore` and `log` actions, a statement with no text, and the type map of a connection.
use std::sync::{Arc, Mutex, PoisonError};

use loco_orm::raw;
use loco_orm::warnings::{WarningAction, WarningPolicy};
use loco_orm_conformance::oracle::{check_held, rails_skipped};
use loco_orm_conformance::prelude::*;

const WARN: &str = "do $$ BEGIN RAISE WARNING 'PostgreSQL SQL warning'; END; $$";
const FOO: &str = "do $$ BEGIN RAISE WARNING 'foo'; END; $$";

struct Message(String);

impl tracing::field::Visit for Message {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        if field.name() == "message" {
            self.0 = format!("{value:?}");
        }
    }
}

/// Keeps the message of every event on `target`.
struct Watch {
    target: &'static str,
    seen: Arc<Mutex<Vec<String>>>,
}

impl tracing::Subscriber for Watch {
    fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
        true
    }
    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        tracing::span::Id::from_u64(1)
    }
    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
    fn event(&self, event: &tracing::Event<'_>) {
        if event.metadata().target() == self.target {
            let mut message = Message(String::new());
            event.record(&mut message);
            self.seen
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(message.0);
        }
    }
    fn enter(&self, _: &tracing::span::Id) {}
    fn exit(&self, _: &tracing::span::Id) {}
}

fn watch(target: &'static str) -> (Arc<Mutex<Vec<String>>>, tracing::subscriber::DefaultGuard) {
    let seen: Arc<Mutex<Vec<String>>> = Arc::default();
    let guard = tracing::subscriber::set_default(Watch {
        target,
        seen: Arc::clone(&seen),
    });
    (seen, guard)
}

fn taken(seen: &Arc<Mutex<Vec<String>>>) -> Vec<String> {
    seen.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_ignores_warnings_when_behavior_ignore() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let db = cx.db();
    let old = db.warnings(WarningPolicy::new(WarningAction::Ignore));
    // The driver reports the server's notice as an event; nothing of it reaches the statement's result.
    let (seen, guard) = watch("sqlx::postgres::notice");
    let result = raw::execute(FOO).run(db).await;
    drop(guard);
    db.warnings(old);
    check("L715", &result.map(|_| Vec::<String>::new()).unwrap());
    let stderr: String = taken(&seen)
        .iter()
        .map(|m| format!("WARNING:  {}\n", m.trim_matches('"')))
        .collect();
    loco_orm_conformance::oracle::check_match("L717", &stderr, r"WARNING:  foo");
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_logs_warnings_when_behavior_log() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let db = cx.db();
    let old = db.warnings(WarningPolicy::new(WarningAction::Log));
    let (seen, guard) = watch("loco_orm::warning");
    raw::execute(WARN).run(db).await.unwrap();
    drop(guard);
    db.warnings(old);
    // Rails logs `[ActiveRecord::SQLWarning] PostgreSQL SQL warning (01000)`; the warning is loco-orm's `Warning`.
    check_held(
        "L725",
        &["assert"],
        taken(&seen)
            .iter()
            .any(|m| m.contains("[loco_orm::Warning] PostgreSQL SQL warning (01000)")),
    );
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_reload_type_map_for_newly_defined_types() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    let db = cx.db();
    raw::execute("CREATE TYPE feeling AS ENUM ('good', 'bad')")
        .run(db)
        .await
        .unwrap();
    // A select of the new type runs only the select: no type map reloading.
    let ((), sql) = loco_orm_conformance::sql::capture(async {
        raw::select_all("SELECT 'good'::feeling")
            .run(db)
            .await
            .unwrap();
    })
    .await;
    check_held("L608", &["assert_queries_count"], sql.statements.len() == 1);
    // Dropping the type reloads the type map.
    let ((), sql) = loco_orm_conformance::sql::capture(async {
        raw::execute("DROP TYPE IF EXISTS feeling")
            .run(db)
            .await
            .unwrap();
    })
    .await;
    check_held(
        "L615",
        &["assert_queries_match"],
        sql.statements
            .iter()
            .any(|s| s.to_lowercase().contains("from pg_type")),
    );
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_only_reload_type_map_once_for_every_unrecognized_type(
) {
    if rails_skipped() {
        return;
    }
    loco_orm::warnings::forget_unknown_oids();
    let cx = Cx::new(&[]).await;
    let db = cx.db();
    let count = |sql: &'static str| async move {
        let ((), seen) = loco_orm_conformance::sql::capture(async {
            raw::select_all(sql).run(db).await.unwrap();
        })
        .await;
        seen.statements.len()
    };
    check_held(
        "L627",
        &["assert_queries_count"],
        count("select 'pg_catalog.pg_class'::regclass").await == 2,
    );
    check_held(
        "L630",
        &["assert_queries_count"],
        count("select 'pg_catalog.pg_class'::regclass").await == 1,
    );
    check_held(
        "L633",
        &["assert_queries_count"],
        count("SELECT NULL::anyarray").await == 2,
    );
}
