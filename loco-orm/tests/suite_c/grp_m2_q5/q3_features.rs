//! Query features: `sum_distinct` / `avg_distinct`, and the scalar
//! aggregate that is sent without a `LIMIT`. SQL snapshots for both dialects, and
//! the same constructs run against SQLite always and Postgres when `ORM_PG_URL` is
//! set. The example of `docs/guide/querying.md` §36 is `guide_distinct_aggregates`.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::sql::*;
use loco_orm::Dialect;

#[model(table_name = "q3_lines")]
pub struct Line {
    pub id: Id<Line>,
    pub qty: i32,
    pub note: Option<String>,
}

const SQLITE_DDL: [&str; 1] = [
    "CREATE TABLE q3_lines (id INTEGER PRIMARY KEY AUTOINCREMENT, qty INTEGER NOT NULL, note TEXT)",
];

const POSTGRES_DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS q3_lines",
    "CREATE TABLE q3_lines (id bigserial PRIMARY KEY, qty integer NOT NULL, note text)",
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
fn distinct_aggregate_snapshots() {
    snap(
        "sum_distinct",
        |d| Line::query().select(sum_distinct(Line::qty)).to_sql(d),
        r#"SELECT CAST((SUM(DISTINCT "q3_lines"."qty")) AS BIGINT) FROM "q3_lines""#,
        r#"SELECT CAST((SUM(DISTINCT "q3_lines"."qty")) AS BIGINT) FROM "q3_lines""#,
    );
    snap(
        "avg_distinct",
        |d| Line::query().select(avg_distinct(Line::qty)).to_sql(d),
        r#"SELECT CAST((AVG(DISTINCT "q3_lines"."qty")) AS DOUBLE PRECISION) FROM "q3_lines""#,
        r#"SELECT CAST((AVG(DISTINCT "q3_lines"."qty")) AS DOUBLE PRECISION) FROM "q3_lines""#,
    );
}

async fn distinct_aggregate_checks(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    for qty in [2, 2, 4, 6] {
        Line::new().set(Line::qty, qty).create().on(db).await?;
    }
    let total: Option<i64> = Line::query().select(sum(Line::qty)).one().on(db).await?;
    let distinct_total: Option<i64> = Line::query()
        .select(sum_distinct(Line::qty))
        .one()
        .on(db)
        .await?;
    let distinct_mean: Option<f64> = Line::query()
        .select(avg_distinct(Line::qty))
        .one()
        .on(db)
        .await?;
    assert_eq!(total, Some(14));
    assert_eq!(distinct_total, Some(12));
    assert_eq!(distinct_mean, Some(4.0));
    guide_distinct_aggregates(db).await?;
    count_values_checks(db).await
}

/// `Select::count_values` counts the values of the first column inside the window.
async fn count_values_checks(db: &Db) -> Result<()> {
    Line::new()
        .set(Line::qty, 8)
        .set(Line::note, "late")
        .create()
        .on(db)
        .await?;
    // Rows 1..=4 have no note, row 5 has one.
    let window = |limit| {
        Line::query()
            .order(Line::id)
            .limit(limit)
            .select(Line::note)
    };
    assert_eq!(window(4).count_values().on(db).await?, 0);
    // `count` counts the selected column too, as Rails does; `size` counts the rows.
    assert_eq!(window(4).count().on(db).await?, 0);
    assert_eq!(window(4).size().on(db).await?, 4);
    assert_eq!(window(5).count_values().on(db).await?, 1);
    Ok(())
}

/// docs/guide/querying.md §36.
async fn guide_distinct_aggregates(db: &Db) -> Result<()> {
    // Add up each quantity once, however often it was ordered.
    let once: Option<i64> = Line::query()
        .select(sum_distinct(Line::qty))
        .one()
        .on(db)
        .await?;
    assert_eq!(once, Some(12));
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    distinct_aggregate_checks(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("q3_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    distinct_aggregate_checks(&db, &POSTGRES_DDL).await?;
    raw::execute("DROP TABLE q3_lines").run().on(&db).await?;
    Ok(())
}
