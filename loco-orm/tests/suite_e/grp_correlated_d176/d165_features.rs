//! Counter updates of unit I2 (D165): `Model::counters(keys)` with `add`, `reset`, `touch` and
//! `touch_columns`, and `has_many(.., counter_cache = column)`. Statement snapshots for SQLite
//! and Postgres; the behaviour runs against SQLite always and Postgres when `ORM_PG_URL` is set.
//! `docs/guide/querying.md` §71 is `guide_counters_page`.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::type_complexity
)]

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

#[model(table_name = "d165_topics")]
#[has_many(replies: Reply, foreign_key = topic_id, counter_cache = replies_count)]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: String,
    pub replies_count: Option<i32>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
    pub written_on: Option<NaiveDateTime>,
}

#[model(table_name = "d165_replies")]
#[belongs_to(topic: Topic, counter_cache = replies_count)]
pub struct Reply {
    pub id: Id<Reply>,
    pub topic_id: Id<Topic>,
}

const SQLITE_DDL: [&str; 2] = [
    "CREATE TABLE d165_topics (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL, \
     replies_count INTEGER, updated_at TEXT, written_on TEXT)",
    "CREATE TABLE d165_replies (id INTEGER PRIMARY KEY AUTOINCREMENT, topic_id INTEGER NOT NULL)",
];

const POSTGRES_DDL: [&str; 4] = [
    "DROP TABLE IF EXISTS d165_replies",
    "DROP TABLE IF EXISTS d165_topics",
    "CREATE TABLE d165_topics (id bigserial PRIMARY KEY, title text NOT NULL, \
     replies_count integer, updated_at timestamp, written_on timestamp)",
    "CREATE TABLE d165_replies (id bigserial PRIMARY KEY, topic_id bigint NOT NULL)",
];

/// The statements `body` sent.
async fn sent<F, Fut>(db: &Db, body: F) -> Vec<String>
where
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = Result<()>>,
{
    let log = Arc::new(Mutex::new(Vec::new()));
    let hook = Arc::clone(&log);
    // The hook stays for the life of the pool: it logs only while `on` is set.
    let on = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let flag = Arc::clone(&on);
    db.on_statement(move |event| {
        if flag.load(std::sync::atomic::Ordering::SeqCst) {
            hook.lock().unwrap().push(event.sql().to_owned());
        }
    });
    body().await.unwrap();
    on.store(false, std::sync::atomic::Ordering::SeqCst);

    log.lock().unwrap().clone()
}

#[track_caller]
fn snap(name: &str, got: &[String], want: &[&str]) {
    assert!(got == want, "{name}\n  got:  {got:#?}\n  want: {want:#?}");
}

async fn seed(db: &Db, ddl: &[&str]) -> Result<Id<Topic>> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let topic = Topic::new()
        .set(Topic::title, "First")
        .create()
        .on(db)
        .await?;
    Reply::new()
        .set(Reply::topic_id, topic.id)
        .create()
        .on(db)
        .await?;
    Ok(topic.id)
}

fn p(dialect: Dialect, n: usize) -> String {
    match dialect {
        Dialect::Sqlite => "?".to_owned(),
        _ => format!("${n}"),
    }
}

/// `Topic.update_counters(id, replies_count: 2)` and friends.
async fn guide_counters_page(db: &Db, id: Id<Topic>) -> Result<()> {
    Topic::counters([id])
        .add(Topic::replies_count, 2)
        .update()
        .on(db)
        .await?;
    assert_eq!(Topic::find(id).on(db).await?.replies_count, Some(3));
    // The counter is thrown off; `reset_counters` counts the rows.
    Topic::counters([id])
        .reset(Topic::replies)
        .update()
        .on(db)
        .await?;
    assert_eq!(Topic::find(id).on(db).await?.replies_count, Some(1));
    Ok(())
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    let dialect = db.dialect();
    let id = seed(db, ddl).await?;
    let n = |i| p(dialect, i);
    let col = format!(r#"COALESCE("d165_topics"."replies_count", {})"#, n(1));

    // `add`: COALESCE(col, 0) + n, no `updated_at`.
    let got = sent(db, || async {
        Topic::counters([id])
            .add(Topic::replies_count, -3)
            .update()
            .on(db)
            .await
            .map(|_| ())
    })
    .await;
    snap(
        "add",
        &got,
        &[&format!(
            r#"UPDATE "d165_topics" SET "replies_count" = {col} - {} WHERE "d165_topics"."id" = {}"#,
            n(2),
            n(3)
        )],
    );
    assert_eq!(Topic::find(id).on(db).await?.replies_count, Some(-2));
    assert!(Topic::find(id).on(db).await?.updated_at.is_some());
    // A batch of keys is one `IN`; a missing row is not an error.
    let got = sent(db, || async {
        Topic::counters([id, Id::new(999)])
            .add(Topic::replies_count, 2)
            .update()
            .on(db)
            .await
            .map(|_| ())
    })
    .await;
    snap(
        "add several",
        &got,
        &[&format!(
            r#"UPDATE "d165_topics" SET "replies_count" = {col} + {} WHERE "d165_topics"."id" IN ({}, {})"#,
            n(2),
            n(3),
            n(4)
        )],
    );
    // `touch` also sets `updated_at`; `touch_columns` the named columns too.
    let got = sent(db, || async {
        Topic::counters([id])
            .add(Topic::replies_count, 1)
            .touch_columns(Topic::written_on)
            .update()
            .on(db)
            .await
            .map(|_| ())
    })
    .await;
    snap(
        "touch_columns",
        &got,
        &[&format!(
            r#"UPDATE "d165_topics" SET "replies_count" = {col} + {}, "updated_at" = {}, "written_on" = {} WHERE "d165_topics"."id" = {}"#,
            n(2),
            n(3),
            n(4),
            n(5)
        )],
    );
    let topic = Topic::find(id).on(db).await?;
    assert!(topic.updated_at.is_some() && topic.written_on.is_some());
    // `reset` counts the related rows (one `COUNT` and one `UPDATE` per key).
    let got = sent(db, || async {
        Topic::counters([id])
            .reset(Topic::replies)
            .update()
            .on(db)
            .await
            .map(|_| ())
    })
    .await;
    assert_eq!(got.len(), 2, "{got:?}");
    assert!(got[0].starts_with("SELECT"), "{got:?}");
    snap(
        "reset update",
        &got[1..],
        &[&format!(
            r#"UPDATE "d165_topics" SET "replies_count" = {} WHERE "d165_topics"."id" = {}"#,
            n(1),
            n(2)
        )],
    );
    guide_counters_page(db, id).await
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("d165_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    for statement in ["DROP TABLE d165_replies", "DROP TABLE d165_topics"] {
        raw::execute(statement).run().on(&db).await?;
    }
    Ok(())
}
