//! Rails `PostgresqlAdapterTest` warning rows, lines 709-843: `warnings_behavior`
//! ignore/log/raise/report/custom, clearing after non-execute queries, allowlists by message and
//! by code, and notice-level exemption. Expectations are Rails'.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::warnings::{Warning, WarningAction, WarningPolicy};

const WARN: &str = "do $$ BEGIN RAISE WARNING 'PostgreSQL SQL warning'; END; $$";

/// A subscriber that remembers every event's message, to prove Log/Report emit and that the
/// dispatcher current before the call still sees everything.
#[derive(Clone, Default)]
struct Seen(Arc<Mutex<Vec<(tracing::Level, String)>>>);

impl tracing::Subscriber for Seen {
    fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
        true
    }
    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        tracing::span::Id::from_u64(1)
    }
    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
    fn event(&self, e: &tracing::Event<'_>) {
        struct V(String);
        impl tracing::field::Visit for V {
            fn record_debug(&mut self, f: &tracing::field::Field, v: &dyn std::fmt::Debug) {
                if f.name() == "message" {
                    self.0 = format!("{v:?}");
                }
            }
        }
        let mut v = V(String::new());
        e.record(&mut v);
        self.0.lock().unwrap().push((*e.metadata().level(), v.0));
    }
    fn enter(&self, _: &tracing::span::Id) {}
    fn exit(&self, _: &tracing::span::Id) {}
}

impl Seen {
    fn ours(&self) -> Vec<(tracing::Level, String)> {
        self.0
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, m)| m.contains("[loco_orm::Warning]"))
            .cloned()
            .collect()
    }
}

async fn connect() -> Option<Db> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("be_pg_warnings: ORM_PG_URL is not set; skipped");
        return None;
    };
    Some(Db::connect(&url).await.unwrap())
}

#[tokio::test(flavor = "current_thread")]
async fn warning_actions() {
    let Some(db) = connect().await else { return };

    // ignores_warnings_when_behavior_ignore (the default captures nothing).
    raw::execute(WARN).run().on(&db).await.unwrap();

    // logs_warnings_when_behavior_log, and the prior dispatcher still gets the event.
    let seen = Seen::default();
    let _g = tracing::subscriber::set_default(seen.clone());
    db.warnings(WarningAction::Log);
    raw::execute(WARN).run().on(&db).await.unwrap();
    let ours = seen.ours();
    assert_eq!(ours.len(), 1, "{ours:?}");
    assert_eq!(ours[0].0, tracing::Level::WARN);
    assert!(ours[0].1.contains("PostgreSQL SQL warning"));
    assert!(
        seen.0
            .lock()
            .unwrap()
            .iter()
            .any(|(l, m)| *l == tracing::Level::WARN
                && m.contains("PostgreSQL SQL warning")
                && !m.contains("[loco_orm::Warning]")),
        "the app's own subscriber must still see the server notice"
    );

    // reports_warnings_when_behavior_report.
    let seen2 = Seen::default();
    let _g2 = tracing::subscriber::set_default(seen2.clone());
    db.warnings(WarningAction::Report);
    raw::execute(WARN).run().on(&db).await.unwrap();
    let ours = seen2.ours();
    assert_eq!(ours.len(), 1, "{ours:?}");
    assert_eq!(ours[0].0, tracing::Level::ERROR);

    // raises_warnings_when_behavior_raise.
    db.warnings(WarningAction::Raise);
    let err = raw::execute(WARN).run().on(&db).await.unwrap_err();
    assert!(
        matches!(&err, loco_orm::Error::Warning(w) if w.message == "PostgreSQL SQL warning"),
        "{err:?}"
    );
    assert!(err.to_string().contains("PostgreSQL SQL warning"));
}

#[tokio::test]
async fn custom_proc() {
    let Some(db) = connect().await else { return };
    // warnings_behavior_can_be_customized_with_a_proc
    let got: Arc<Mutex<Vec<Warning>>> = Arc::default();
    let sink = Arc::clone(&got);
    db.warnings(WarningAction::Custom(Arc::new(move |w| {
        sink.lock().unwrap().push(w.clone());
    })));
    raw::execute(WARN).run().on(&db).await.unwrap();
    let got = got.lock().unwrap();
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].message, "PostgreSQL SQL warning");
    assert_eq!(got[0].level, "WARNING");
}

#[tokio::test]
async fn clearing_and_errors() {
    let Some(db) = connect().await else { return };
    db.warnings(WarningAction::Raise);

    // clears_warnings_after_handling_non_execute_query: a clean statement after a raised
    // warning does not see it again.
    raw::execute(WARN).run().on(&db).await.unwrap_err();
    raw::execute("select 1").run().on(&db).await.unwrap();

    // clears_warnings_after_non_execute_warning_action_raises: same through a read.
    raw::execute(WARN).run().on(&db).await.unwrap_err();
    let (one,): (i32,) = raw::query("select 1").one().on(&db).await.unwrap();
    assert_eq!(one, 1);

    // handles_warnings_after_non_execute_query_raises: a warning raised inside a read raises.
    raw::execute(
        "create or replace function bpw_warn() returns int language plpgsql as \
         $$ begin raise warning 'PostgreSQL SQL warning'; return 1; end $$",
    )
    .run()
    .on(&db)
    .await
    .ok();
    let err = raw::query::<(i32,)>("select bpw_warn()")
        .one()
        .on(&db)
        .await
        .unwrap_err();
    assert!(matches!(err, loco_orm::Error::Warning(_)), "{err:?}");
    raw::execute("drop function if exists bpw_warn()")
        .run()
        .on(&db)
        .await
        .ok();

    // warning_action_does_not_hide_non_execute_query_error: the statement's error wins.
    raw::execute(
        "create function bpw_warn_fail() returns int language plpgsql as \
        $$ begin raise warning 'PostgreSQL SQL warning'; return 1/0; end $$",
    )
    .run()
    .on(&db)
    .await
    .ok();
    let err = raw::query::<(i32,)>("select bpw_warn_fail()")
        .one()
        .on(&db)
        .await
        .unwrap_err();
    assert!(!matches!(err, loco_orm::Error::Warning(_)), "{err:?}");
    raw::execute("drop function if exists bpw_warn_fail()")
        .run()
        .on(&db)
        .await
        .ok();
}

#[tokio::test]
async fn allowlists_and_notice_level() {
    let Some(db) = connect().await else { return };

    // allowlist_of_warnings_to_ignore
    db.warnings(WarningPolicy::new(WarningAction::Raise).ignore_message("PostgreSQL SQL warning"));
    raw::execute(WARN).run().on(&db).await.unwrap();
    // a different message still raises
    raw::execute("do $$ BEGIN RAISE WARNING 'another'; END; $$")
        .run()
        .on(&db)
        .await
        .unwrap_err();

    // allowlist_of_warning_codes_to_ignore (WARNING's class-level SQLSTATE, see the module docs)
    db.warnings(WarningPolicy::new(WarningAction::Raise).ignore_code("01000"));
    raw::execute(WARN).run().on(&db).await.unwrap();

    // does_not_raise_notice_level_warnings
    db.warnings(WarningAction::Raise);
    raw::execute("DROP TABLE IF EXISTS non_existent_table")
        .run()
        .on(&db)
        .await
        .unwrap();
}

/// Rails `only_warn_on_first_encounter_of_unrecognized_oid`: loco-orm has no String fallback for
/// a type it does not know, so there is nothing to warn about; decoding it is a typed error.
#[tokio::test]
async fn unrecognized_oid_is_a_typed_error() {
    let Some(db) = connect().await else { return };
    // `regclass` has no Rust mapping here.
    let r = raw::query::<(i64,)>("select 'pg_catalog.pg_class'::regclass")
        .one()
        .on(&db)
        .await;
    assert!(matches!(r, Err(loco_orm::Error::Decode { .. })), "{r:?}");
}

#[model(table_name = "bpw_view")]
pub struct Viewed {
    pub id: Id<Viewed>,
    pub name: String,
}

#[model(table_name = "bpw_copy")]
pub struct Copied {
    pub id: Id<Copied>,
    pub name: String,
}

/// The cursor path (`stream`): a warning raised while the rows were read ends the stream with
/// `Error::Warning` once the rows are all delivered; with `Ignore` the stream is unchanged.
#[tokio::test]
async fn stream_path() {
    // Its own function: `clearing_and_errors` runs in parallel and drops `bpw_warn()`.
    let Some(db) = connect().await else { return };
    raw::execute(
        "create or replace function bpw_warn_stream() returns bigint language plpgsql as \
         $$ begin raise warning 'PostgreSQL SQL warning'; return 1; end $$",
    )
    .run()
    .on(&db)
    .await
    .unwrap();
    raw::execute(
        "create or replace view bpw_view as select bpw_warn_stream() as id, 'x'::text as name",
    )
    .run()
    .on(&db)
    .await
    .unwrap();
    db.warnings(WarningAction::Ignore);
    let mut rows = Viewed::filter(Viewed::name.eq("x"))
        .stream()
        .on(&db)
        .await
        .unwrap();
    assert!(rows.next().await.unwrap().is_some());
    assert!(rows.next().await.unwrap().is_none());

    db.warnings(WarningAction::Raise);
    let mut rows = Viewed::filter(Viewed::name.eq("x"))
        .stream()
        .on(&db)
        .await
        .unwrap();
    assert!(rows.next().await.unwrap().is_some());
    let err = rows.next().await.unwrap_err();
    assert!(matches!(err, loco_orm::Error::Warning(_)), "{err:?}");
    db.warnings(WarningAction::Ignore);
    raw::execute("drop view bpw_view")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("drop function bpw_warn_stream()")
        .run()
        .on(&db)
        .await
        .unwrap();
}

/// The COPY path: a statement trigger that raises a warning is seen when `insert_all` goes
/// through `COPY` (threshold 2), and not when the policy is `Ignore`.
#[tokio::test]
async fn copy_path() {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("be_pg_warnings: ORM_PG_URL is not set; skipped");
        return;
    };
    let db = Db::connect_with(loco_orm::ConnectOptions::new(url).copy_threshold(Some(2)))
        .await
        .unwrap();
    for q in [
        "drop table if exists bpw_copy",
        "create table bpw_copy (id bigserial primary key, name text not null)",
        "create or replace function bpw_copy_warn() returns trigger language plpgsql as \
         $$ begin raise warning 'PostgreSQL SQL warning'; return null; end $$",
        "create trigger bpw_copy_t before insert on bpw_copy for each statement \
         execute function bpw_copy_warn()",
    ] {
        raw::execute(q).run().on(&db).await.unwrap();
    }
    let rows = || ["a", "b", "c"].map(|n| Copied::new().set(Copied::name, n));
    db.warnings(WarningAction::Ignore);
    Copied::insert_all(rows()).run().on(&db).await.unwrap();

    let got: Arc<Mutex<Vec<Warning>>> = Arc::default();
    let sink = Arc::clone(&got);
    db.warnings(WarningAction::Custom(Arc::new(move |w| {
        sink.lock().unwrap().push(w.clone());
    })));
    Copied::insert_all(rows()).run().on(&db).await.unwrap();
    assert_eq!(got.lock().unwrap().len(), 1, "COPY saw the warning");

    db.warnings(WarningAction::Raise);
    let err = Copied::insert_all(rows()).run().on(&db).await.unwrap_err();
    assert!(matches!(err, loco_orm::Error::Warning(_)), "{err:?}");
    db.warnings(WarningAction::Ignore);
    raw::execute("drop table bpw_copy")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("drop function bpw_copy_warn()")
        .run()
        .on(&db)
        .await
        .unwrap();
}

#[model(table_name = "be_oids")]
pub struct Oid {
    pub id: Id<Oid>,
    #[column(default)]
    pub kind: Option<String>,
}

/// A column of a type that is not read natively is warned about by the statement that reads it first, a
/// create too.
#[tokio::test(flavor = "current_thread")]
async fn a_create_warns_of_an_unknown_type() {
    let Some(db) = connect().await else { return };
    raw::execute("CREATE TABLE be_oids (id bigserial PRIMARY KEY, kind regcollation)")
        .run()
        .on(&db)
        .await
        .unwrap();
    let seen = Seen::default();
    let _guard = tracing::subscriber::set_default(seen.clone());
    Oid::new().create().on(&db).await.unwrap();
    let warned = |(level, text): &&(tracing::Level, String)| {
        *level == tracing::Level::WARN
            && text.contains("failed to recognize type of 'regcollation'")
    };
    assert_eq!(seen.0.lock().unwrap().iter().filter(warned).count(), 1);
}
