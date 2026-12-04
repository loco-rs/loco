//! Query features of unit Q4: `avg_decimal`. SQL snapshots for both dialects, and
//! the same constructs run against SQLite always and Postgres when `ORM_PG_URL` is
//! set. The example of `docs/guide/querying.md` §37 is `guide_avg_decimal`.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table = "q4_lines")]
pub struct Line {
    pub id: Id<Line>,
    pub qty: i32,
    pub price: Decimal,
}

const SQLITE_DDL: [&str; 1] = [
    "CREATE TABLE q4_lines (id INTEGER PRIMARY KEY AUTOINCREMENT, qty INTEGER NOT NULL, price NUMERIC NOT NULL)",
];

const POSTGRES_DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS q4_lines",
    "CREATE TABLE q4_lines (id bigserial PRIMARY KEY, qty integer NOT NULL, price numeric(10,2) NOT NULL)",
];

#[track_caller]
fn snap<F>(name: &str, build: F, sqlite: &str, postgres: &str)
where
    F: Fn(Dialect) -> Result<String>,
{
    let [s, p] = [Dialect::Sqlite, Dialect::Postgres].map(|d| build(d).unwrap());
    assert!(
        s == sqlite && p == postgres,
        "{name}\n  sqlite:   {s}\n  postgres: {p}"
    );
}

#[test]
fn avg_decimal_snapshots() {
    snap(
        "avg_decimal",
        |d| Line::query().select(avg_decimal(Line::qty)).to_sql(d),
        r#"SELECT AVG("q4_lines"."qty") FROM "q4_lines""#,
        r#"SELECT AVG("q4_lines"."qty") FROM "q4_lines""#,
    );
}

fn dec(text: &str) -> Decimal {
    text.parse().unwrap()
}

async fn checks(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run(db).await?;
    }
    let none: Option<Decimal> = Line::query().select(avg_decimal(Line::qty)).one(db).await?;
    assert_eq!(none, None);
    for (qty, price) in [(1, "1.50"), (2, "2.50"), (4, "3.00"), (5, "4.00")] {
        Line::new().qty(qty).price(dec(price)).create(db).await?;
    }
    let price: Option<Decimal> = Line::query()
        .select(avg_decimal(Line::price))
        .one(db)
        .await?;
    assert_eq!(price, Some(dec("2.75")));
    guide_avg_decimal(db).await
}

/// docs/guide/querying.md §37.
async fn guide_avg_decimal(db: &Db) -> Result<()> {
    // The mean of an integer or decimal column, as Rails' `average` gives it.
    let mean: Option<Decimal> = Line::query().select(avg_decimal(Line::qty)).one(db).await?;
    assert_eq!(mean, Some(dec("3")));
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    checks(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = std::env::var("ORM_PG_URL") else {
        eprintln!("q4_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    checks(&db, &POSTGRES_DDL).await?;
    raw::execute("DROP TABLE q4_lines").run(&db).await?;
    Ok(())
}
