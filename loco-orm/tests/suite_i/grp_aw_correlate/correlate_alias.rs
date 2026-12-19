//! `correlate_alias` (D928): a subquery over the same table as the outer query, with its own
//! table alias, so `UPDATE cs_posts SET replies = (SELECT COUNT(*) FROM cs_posts AS reply WHERE
//! reply.reply_to_id = cs_posts.id)` keeps the outer column on the outer table. SQLite always;
//! Postgres when `ORM_PG_URL` is set.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::sql::{cast, coalesce, count};
use loco_orm::{alias, correlate_alias};

#[model(table_name = "ca_posts")]
pub struct Pst {
    pub id: Id<Pst>,
    pub reply_to_id: Option<Id<Pst>>,
    pub replies: i32,
}

alias!(Reply = Pst as "reply");

const SQLITE_DDL: [&str; 1] = [
    "CREATE TABLE ca_posts (id INTEGER PRIMARY KEY AUTOINCREMENT, reply_to_id INTEGER, replies INTEGER NOT NULL DEFAULT 0)",
];
const POSTGRES_DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS ca_posts",
    "CREATE TABLE ca_posts (id bigserial PRIMARY KEY, reply_to_id bigint, replies integer NOT NULL DEFAULT 0)",
];

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    for sql in [
        "INSERT INTO ca_posts (reply_to_id) VALUES (NULL)",
        "INSERT INTO ca_posts (reply_to_id) VALUES (1)",
        "INSERT INTO ca_posts (reply_to_id) VALUES (1)",
        "INSERT INTO ca_posts (reply_to_id) VALUES (2)",
    ] {
        raw::execute(sql).run().on(db).await?;
    }
    let replies = correlate_alias::<Reply, Pst>()
        .filter(Reply::col(Pst::reply_to_id).eq(Pst::id))
        .scalar(count());
    Pst::query()
        .all_rows()
        .change()
        .set(Pst::replies, cast::<i32, _>(coalesce(replies, 0i64)))
        .update_all()
        .on(db)
        .await?;
    let got: Vec<i32> = Pst::query()
        .order(Pst::id)
        .select(Pst::replies)
        .all()
        .on(db)
        .await?;
    assert_eq!(got, vec![2, 1, 0, 0]);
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
        eprintln!("correlate_alias: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    raw::execute("DROP TABLE ca_posts").run().on(&db).await?;
    Ok(())
}
