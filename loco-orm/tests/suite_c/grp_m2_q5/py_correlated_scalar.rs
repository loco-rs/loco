//! A correlated scalar subquery (unit PY, D665): `Correlated::scalar(expr)` (SA, D947) reads columns
//! of the enclosing statement's table, in an `UPDATE .. SET col = (SELECT ..)` and in a filter.
//! SQLite always; PostgreSQL when `ORM_PG_URL` is set.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::expr::{coalesce_of, max};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::types::Nullable;
use loco_orm::Dialect;

#[model(table_name = "py_cs_authors")]
pub struct Writer {
    pub id: Id<Writer>,
    pub name: String,
    pub latest_year: i32,
}

#[model(table_name = "py_cs_books")]
pub struct Volume {
    pub id: Id<Volume>,
    pub writer_id: Id<Writer>,
    pub year: i32,
}

fn latest() -> Expr<Writer, i32, Nullable> {
    Volume::query()
        .correlate::<Writer>()
        .filter(Volume::writer_id.eq(Writer::id))
        .scalar(max(Volume::year))
}

#[test]
fn sql_names_the_outer_table() {
    let q = Writer::filter(Writer::latest_year.lt(latest()));
    for (d, p) in [(Dialect::Sqlite, "?"), (Dialect::Postgres, "$1")] {
        let _ = p;
        let sql = q.to_sql(d).unwrap();
        assert!(
            sql.contains(
                r#"(SELECT MAX("py_cs_books"."year") FROM "py_cs_books" WHERE "py_cs_books"."writer_id" = "py_cs_authors"."id")"#
            ),
            "{sql}"
        );
    }
}

async fn run(db: &Db, ddl: &[&str]) -> Result<()> {
    for s in ddl {
        raw::execute(s).run().on(db).await?;
    }
    let a = Writer::new()
        .set(Writer::name, "a")
        .set(Writer::latest_year, 0)
        .create()
        .on(db)
        .await?;
    let b = Writer::new()
        .set(Writer::name, "b")
        .set(Writer::latest_year, 0)
        .create()
        .on(db)
        .await?;
    let c = Writer::new()
        .set(Writer::name, "c")
        .set(Writer::latest_year, 7)
        .create()
        .on(db)
        .await?;
    for (w, y) in [(a.id, 1990), (a.id, 2005), (b.id, 1970)] {
        Volume::new()
            .set(Volume::writer_id, w)
            .set(Volume::year, y)
            .create()
            .on(db)
            .await?;
    }
    // Filter: writers whose stored year is behind their newest volume (c has no volume: NULL).
    let behind = Writer::filter(Writer::latest_year.lt(latest()))
        .order(Writer::name)
        .all()
        .on(db)
        .await?;
    assert_eq!(
        behind.iter().map(|w| w.name.as_str()).collect::<Vec<_>>(),
        ["a", "b"]
    );
    // Update: copy each writer's newest volume year; a writer with none keeps its value.
    let n = Writer::filter(Writer::name.ne(""))
        .change()
        .set(
            Writer::latest_year,
            coalesce_of(latest(), Writer::latest_year),
        )
        .update_all()
        .on(db)
        .await?;
    assert_eq!(n, 3);
    let years: Vec<(String, i32)> = Writer::query()
        .order(Writer::name)
        .all()
        .on(db)
        .await?
        .into_iter()
        .map(|w| (w.name, w.latest_year))
        .collect();
    assert_eq!(
        years,
        [("a".into(), 2005), ("b".into(), 1970), ("c".into(), 7)]
    );
    let _ = c;
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    run(
        &db,
        &[
            "CREATE TABLE py_cs_authors (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, latest_year INTEGER NOT NULL)",
            "CREATE TABLE py_cs_books (id INTEGER PRIMARY KEY AUTOINCREMENT, writer_id INTEGER NOT NULL, year INTEGER NOT NULL)",
        ],
    )
    .await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("py_correlated_scalar: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    let result = run(
        &db,
        &[
            "DROP TABLE IF EXISTS py_cs_books",
            "DROP TABLE IF EXISTS py_cs_authors",
            "CREATE TABLE py_cs_authors (id bigserial PRIMARY KEY, name text NOT NULL, latest_year integer NOT NULL)",
            "CREATE TABLE py_cs_books (id bigserial PRIMARY KEY, writer_id bigint NOT NULL, year integer NOT NULL)",
        ],
    )
    .await;
    for s in ["DROP TABLE py_cs_books", "DROP TABLE py_cs_authors"] {
        raw::execute(s).run().on(&db).await?;
    }
    result
}
