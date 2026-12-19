//! A finder on a native `char(n)` column matches on Postgres whatever the key's width (D1361).
//! The model pads a short key (D1965), and the server compares `bpchar` ignoring the padding only
//! when the parameter is not typed `text`. A full-width key has no padding and binds as `text`,
//! so the same finder SQL runs with two parameter shapes; the prepared-statement cache must not
//! let the first shape decide the second. SQLite always; Postgres when `ORM_PG_URL` is set.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "srb_parts")]
pub struct Part {
    #[primary_key]
    #[column(char = 6)]
    pub code: String,
    pub label: String,
}

const SQLITE_DDL: [&str; 1] =
    ["CREATE TABLE srb_parts (code CHAR(6) PRIMARY KEY, label TEXT NOT NULL)"];
const POSTGRES_DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS srb_parts",
    "CREATE TABLE srb_parts (code char(6) PRIMARY KEY, label text NOT NULL)",
];

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    Part::new()
        .set(Part::code, "AB")
        .set(Part::label, "short")
        .create()
        .on(db)
        .await?;
    Part::new()
        .set(Part::code, "ABCDEF")
        .set(Part::label, "full")
        .create()
        .on(db)
        .await?;
    // Full-width keys first and last, short keys in between, more times than the pool has
    // connections, so every connection sees both shapes in both orders.
    for _ in 0..12 {
        assert_eq!(Part::find("ABCDEF").on(db).await?.label, "full");
        assert_eq!(Part::find("AB").on(db).await?.label, "short");
        let by_filter = Part::query()
            .filter(Part::code.eq("AB"))
            .sole()
            .on(db)
            .await?;
        assert_eq!(by_filter.label, "short");
        let by_full = Part::query()
            .filter(Part::code.eq("ABCDEF"))
            .sole()
            .on(db)
            .await?;
        assert_eq!(by_full.label, "full");
        assert_eq!(
            Part::query()
                .filter(Part::code.in_list(["AB", "ABCDEF", "ZZ"]))
                .count()
                .on(db)
                .await?,
            2
        );
    }
    assert!(Part::find("ZZ").on(db).await.is_err());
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
        eprintln!("sr_char_bpchar: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    raw::execute("DROP TABLE srb_parts").run().on(&db).await?;
    Ok(())
}
