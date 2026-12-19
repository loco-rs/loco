//! Deferred audit XC (D1845): when an upsert touches `updated_at`. Rails' `InsertAll` moves it only
//! when a value the conflict writes changes (`insert_all.rb:284-292`), and not at all when the update
//! is custom SQL (`on_duplicate: Arel.sql(..)`, `postgresql_adapter.rb:672-675`,
//! `sqlite3_adapter.rb:488`). SQLite always, PostgreSQL when `ORM_PG_URL` is set.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::excluded;
use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "xc_us_members")]
pub struct Member {
    pub id: Id<Member>,
    pub email: String,
    pub score: i32,
    pub updated_at: Timestamp,
}

fn day(d: &str) -> Timestamp {
    chrono::NaiveDateTime::parse_from_str(&format!("{d} 00:00:00"), "%Y-%m-%d %H:%M:%S")
        .unwrap()
        .and_utc()
}

async fn run(db: &Db, ddl: &[&str]) {
    for s in ddl {
        raw::execute(s).run().on(db).await.unwrap();
    }
    let seed = day("2026-02-01");
    Member::new()
        .set(Member::email, "a@x.io")
        .set(Member::score, 10)
        .set(Member::updated_at, seed)
        .create()
        .on(db)
        .await
        .unwrap();
    let stamp = || async {
        Member::filter(Member::email.eq("a@x.io"))
            .first()
            .on(db)
            .await
            .unwrap()
            .unwrap()
            .updated_at
    };
    // The same values: nothing changes, `updated_at` stays.
    Member::upsert_all([Member::new()
        .set(Member::email, "a@x.io")
        .set(Member::score, 10)
        .set(Member::updated_at, seed)])
    .on_conflict(Member::email)
    .update((Member::score,))
    .run()
    .on(db)
    .await
    .unwrap();
    assert_eq!(stamp().await, seed);
    // A custom update is written as given and touches nothing.
    Member::upsert_all([Member::new()
        .set(Member::email, "a@x.io")
        .set(Member::score, 5)
        .set(Member::updated_at, seed)])
    .on_conflict(Member::email)
    .set(Member::score, Member::score + excluded(Member::score))
    .run()
    .on(db)
    .await
    .unwrap();
    let row = Member::filter(Member::email.eq("a@x.io"))
        .first()
        .on(db)
        .await
        .unwrap()
        .unwrap();
    assert_eq!((row.score, row.updated_at), (15, seed));
    // A changed value moves it.
    Member::upsert_all([Member::new()
        .set(Member::email, "a@x.io")
        .set(Member::score, 99)
        .set(Member::updated_at, seed)])
    .on_conflict(Member::email)
    .update((Member::score,))
    .run()
    .on(db)
    .await
    .unwrap();
    assert!(stamp().await > seed);
}

#[tokio::test]
async fn sqlite_upsert_stamps() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    run(
        &db,
        &["CREATE TABLE xc_us_members (id INTEGER PRIMARY KEY AUTOINCREMENT, email TEXT NOT NULL UNIQUE, \
           score INTEGER NOT NULL, updated_at TEXT NOT NULL)"],
    )
    .await;
}

#[tokio::test]
async fn postgres_upsert_stamps() {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    run(
        &db,
        &[
            "DROP TABLE IF EXISTS xc_us_members",
            "CREATE TABLE xc_us_members (id bigserial PRIMARY KEY, email text NOT NULL UNIQUE, \
             score integer NOT NULL, updated_at timestamptz NOT NULL)",
        ],
    )
    .await;
    raw::execute("DROP TABLE xc_us_members")
        .run()
        .on(&db)
        .await
        .unwrap();
}
