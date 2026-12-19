//! Query features of unit Q4: `avg_decimal`, `first_n` / `last_n` and `nth` / `nth_last`. SQL snapshots for both dialects, and
//! the same constructs run against SQLite always and Postgres when `ORM_PG_URL` is
//! set. The example of `docs/guide/querying.md` §37 is `guide_avg_decimal`, §38 is `guide_nth`.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::sql::*;
use loco_orm::Dialect;
use std::sync::{Arc, Mutex};

#[model(table_name = "q4_lines")]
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
        raw::execute(statement).run().on(db).await?;
    }
    let none: Option<Decimal> = Line::query()
        .select(avg_decimal(Line::qty))
        .one()
        .on(db)
        .await?;
    assert_eq!(none, None);
    for (qty, price) in [(1, "1.50"), (2, "2.50"), (4, "3.00"), (5, "4.00")] {
        Line::new()
            .set(Line::qty, qty)
            .set(Line::price, dec(price))
            .create()
            .on(db)
            .await?;
    }
    let price: Option<Decimal> = Line::query()
        .select(avg_decimal(Line::price))
        .one()
        .on(db)
        .await?;
    assert_eq!(price, Some(dec("2.75")));
    guide_avg_decimal(db).await?;
    nth_checks(db).await
}

/// docs/guide/querying.md §37.
async fn guide_avg_decimal(db: &Db) -> Result<()> {
    // The mean of an integer or decimal column, as Rails' `average` gives it.
    let mean: Option<Decimal> = Line::query()
        .select(avg_decimal(Line::qty))
        .one()
        .on(db)
        .await?;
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
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("q4_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    checks(&db, &POSTGRES_DDL).await?;
    raw::execute("DROP TABLE q4_lines").run().on(&db).await?;
    Ok(())
}

/// The statement the last call sent.
fn sent(log: &Arc<Mutex<Vec<String>>>) -> String {
    log.lock().unwrap().last().cloned().unwrap_or_default()
}

/// `?` for SQLite, `$n` for Postgres, numbered in order.
fn ph(db: &Db, text: &str) -> String {
    if db.dialect() == Dialect::Sqlite {
        return text.to_owned();
    }
    let mut n = 0;
    text.chars()
        .map(|c| {
            if c == '?' {
                n += 1;
                format!("${n}")
            } else {
                c.to_string()
            }
        })
        .collect()
}

const SELECT: &str =
    r#"SELECT "q4_lines"."id", "q4_lines"."qty", "q4_lines"."price" FROM "q4_lines""#;

/// `first_n`, `last_n`, `nth` and `nth_last`: the table holds quantities 1, 2, 4, 5.
async fn nth_checks(db: &Db) -> Result<()> {
    let log = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&log);
    db.on_statement(move |e| sink.lock().unwrap().push(e.sql().to_owned()));
    let qty = |rows: Vec<Line>| rows.into_iter().map(|l| l.qty).collect::<Vec<_>>();
    let first = Line::query().first_n(2).on(db).await?;
    assert_eq!(
        sent(&log),
        ph(
            db,
            &format!(r#"{SELECT} ORDER BY "q4_lines"."id" ASC LIMIT ?"#)
        )
    );
    assert_eq!(qty(first), [1, 2]);
    let last = Line::query().last_n(2).on(db).await?;
    assert_eq!(
        sent(&log),
        ph(
            db,
            &format!(r#"{SELECT} ORDER BY "q4_lines"."id" DESC LIMIT ?"#)
        )
    );
    // Back in the query's order.
    assert_eq!(qty(last), [4, 5]);
    let third = Line::query().nth(2).on(db).await?;
    assert_eq!(
        sent(&log),
        ph(
            db,
            &format!(r#"{SELECT} ORDER BY "q4_lines"."id" ASC LIMIT ? OFFSET ?"#)
        )
    );
    assert_eq!(third.map(|l| l.qty), Some(4));
    let second_last = Line::query().nth_last(1).on(db).await?;
    assert_eq!(
        sent(&log),
        ph(
            db,
            &format!(r#"{SELECT} ORDER BY "q4_lines"."id" DESC LIMIT ? OFFSET ?"#)
        )
    );
    assert_eq!(second_last.map(|l| l.qty), Some(4));
    // Past the end there is no row; an offset of the query is counted from.
    assert!(Line::query().nth(9).on(db).await?.is_none());
    let offset = Line::query().offset(1).nth(1).on(db).await?;
    assert_eq!(offset.map(|l| l.qty), Some(4));
    // Over a window, `nth_last` reads that window backwards.
    let in_window = Line::query().limit(3).nth_last(1).on(db).await?;
    assert_eq!(in_window.map(|l| l.qty), Some(2));
    guide_nth(db).await
}

/// docs/guide/querying.md §38.
async fn guide_nth(db: &Db) -> Result<()> {
    // Rails' `second` and `second_to_last`.
    let second = Line::query().nth(1).on(db).await?;
    let second_to_last = Line::query().nth_last(1).on(db).await?;
    assert_eq!(second.map(|l| l.qty), Some(2));
    assert_eq!(second_to_last.map(|l| l.qty), Some(4));
    Ok(())
}
