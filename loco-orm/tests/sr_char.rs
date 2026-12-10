//! `#[column(char = N)]` (unit SR, D1965): a fixed-width text column. Writes and finders pad with
//! spaces to `N`; a read trims them, so the app never sees the padding. SQLite always; Postgres
//! (a `varchar(n)` column holding blank-padded text; a native `char(n)` pads itself) when `ORM_PG_URL` is set. `docs/guide/querying.md` is `guide_char`.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table = "src_parts")]
pub struct Part {
    #[key]
    #[column(char = 6)]
    pub code: String,
    #[column(char = 4)]
    pub bin: Option<String>,
}

/// A native `char(4)` key: on Postgres the padded and the full-width lookups must not share a
/// cached prepared statement typed for the other.
#[model(table = "src_native")]
pub struct Native {
    #[key]
    #[column(char = 4)]
    pub code: String,
}

const SQLITE_DDL: [&str; 2] = [
    "CREATE TABLE src_parts (code CHAR(6) PRIMARY KEY, bin CHAR(4))",
    "CREATE TABLE src_native (code CHAR(4) PRIMARY KEY)",
];
const POSTGRES_DDL: [&str; 4] = [
    "DROP TABLE IF EXISTS src_native",
    "CREATE TABLE src_native (code char(4) PRIMARY KEY)",
    "DROP TABLE IF EXISTS src_parts",
    "CREATE TABLE src_parts (code varchar(6) PRIMARY KEY, bin varchar(4))",
];

/// `Part.create!(code: "AB")` stores `"AB    "`; `Part.find("AB")`, `where(code: "AB")` still match,
/// and `part.code` is `"AB"` again.
async fn guide_char(db: &Db) -> Result<()> {
    Part::new().code("AB").bin("x").create(db).await?;
    let part = Part::find("AB", db).await?;
    assert_eq!(part.code, "AB");
    assert_eq!(part.bin.as_deref(), Some("x"));
    let by_filter = Part::query().filter(Part::code.eq("AB")).one(db).await?;
    assert_eq!(by_filter.code, "AB");
    assert_eq!(
        Part::query()
            .filter(Part::code.in_list(["AB", "ZZ"]))
            .count(db)
            .await?,
        1
    );
    // The row holds the padded text, whatever the app sees.
    let stored: Vec<(String,)> = raw::query("SELECT code FROM src_parts WHERE length(code) = 6")
        .all(db)
        .await?;
    assert_eq!(stored.len(), 1);
    Ok(())
}

/// Full-width and short keys alternate over one statement shape, many times, on a pool of
/// several connections: every lookup finds its row whichever connection prepared the statement.
async fn mixed_widths(db: &Db) -> Result<()> {
    Native::new().code("ABCD").create(db).await?;
    Native::new().code("AB").create(db).await?;
    for _ in 0..40 {
        assert_eq!(Native::find("ABCD", db).await?.code, "ABCD");
        assert_eq!(Native::find("AB", db).await?.code, "AB");
    }
    Ok(())
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run(db).await?;
    }
    guide_char(db).await?;
    mixed_widths(db).await
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await?;
    Ok(())
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = std::env::var("ORM_PG_URL") else {
        eprintln!("sr_char: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    raw::execute("DROP TABLE src_parts").run(&db).await?;
    raw::execute("DROP TABLE src_native").run(&db).await?;
    Ok(())
}
