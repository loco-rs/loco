//! `change().<col>(expression).update_all` (D941, D1835): Rails `update_all("n = n + 1")`
//! is a bare UPDATE (`relation.rb:602`): it leaves `updated_at` alone; `touch_all` stamps it.
//! SQLite always; Postgres when `ORM_PG_URL` is set. `docs/guide/querying.md` §173.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use chrono::{NaiveDate, NaiveDateTime};
use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "nte_users")]
pub struct Visitor {
    pub id: Id<Visitor, i32>,
    pub sign_in_count: i32,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
}

const SQLITE_DDL: [&str; 1] = [
    "CREATE TABLE nte_users (id INTEGER PRIMARY KEY AUTOINCREMENT, sign_in_count INTEGER NOT NULL, updated_at TEXT)",
];
const POSTGRES_DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS nte_users",
    "CREATE TABLE nte_users (id serial PRIMARY KEY, sign_in_count integer NOT NULL, updated_at timestamp)",
];

/// `User.where(id: 1).update_all("sign_in_count = sign_in_count + 1")`, no `updated_at`.
async fn guide_no_touch_expr(db: &Db) -> Result<()> {
    Visitor::filter(Visitor::id.eq(Id::new(1)))
        .change()
        .set(Visitor::sign_in_count, Visitor::sign_in_count + 1)
        .update_all()
        .on(db)
        .await?;
    Ok(())
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let old = NaiveDate::from_ymd_opt(2016, 1, 1)
        .and_then(|d| d.and_hms_opt(8, 0, 0))
        .unwrap();
    Visitor::new()
        .set(Visitor::sign_in_count, 1)
        .set(Visitor::updated_at, old)
        .create()
        .on(db)
        .await?;
    let id = Visitor::query().sole().on(db).await?.id;
    guide_no_touch_expr(db).await?;
    let quiet = Visitor::find(id).on(db).await?;
    assert_eq!(quiet.sign_in_count, 2);
    assert_eq!(quiet.updated_at, Some(old));
    // `update_all` never stamps, however often it runs.
    Visitor::filter(Visitor::id.eq(id))
        .change()
        .set(Visitor::sign_in_count, Visitor::sign_in_count + 1)
        .update_all()
        .on(db)
        .await?;
    let still = Visitor::find(id).on(db).await?;
    assert_eq!(still.sign_in_count, 3);
    assert_eq!(still.updated_at, Some(old));
    // `touch_all` is the explicit stamp.
    Visitor::filter(Visitor::id.eq(id))
        .change()
        .touch_all(None)
        .on(db)
        .await?;
    let loud = Visitor::find(id).on(db).await?;
    assert!(loud.updated_at > Some(old));
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("no_touch_expr: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    raw::execute("DROP TABLE nte_users").run().on(&db).await?;
    Ok(())
}
