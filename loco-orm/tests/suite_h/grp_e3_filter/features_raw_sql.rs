//! Feature `raw_sql` (KPI 7): `raw::query` runs SQL you wrote, binds parameters, and decodes
//! each row by position into a model or a tuple of column types; `raw::execute` returns the
//! rows affected. Guide: `querying.md` §20. SQLite always, PostgreSQL when `ORM_PG_URL` is set.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::type_complexity
)]

use loco_orm::prelude::*;
use loco_orm::{raw, Dialect};

#[model(table_name = "frs_books")]
pub struct Book {
    pub id: Id<Book>,
    pub title: String,
    pub year: i32,
    pub note: Option<String>,
}

const SQLITE_DDL: [&str; 1] = [
    "CREATE TABLE frs_books (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     title TEXT NOT NULL, year INTEGER NOT NULL, note TEXT)",
];
const POSTGRES_DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS frs_books",
    "CREATE TABLE frs_books (id bigserial PRIMARY KEY, title text NOT NULL, year integer NOT NULL, note text)",
];

/// The dialect's own placeholder: `?` or `$n`.
fn ph(db: &Db, n: u8) -> String {
    match db.dialect() {
        Dialect::Postgres => format!("${n}"),
        _ => "?".to_owned(),
    }
}

async fn every_check(db: &Db) -> Result<()> {
    for (title, year, note) in [
        ("Dune", 1965, Some("sf")),
        ("Emma", 1815, None),
        ("Ubik", 1969, Some("sf")),
    ] {
        Book::new()
            .set(Book::title, title)
            .set(Book::year, year)
            .set(Book::note, note.map(str::to_owned))
            .create()
            .on(db)
            .await?;
    }

    // Rows decode into the model, with a bound parameter.
    let old: Vec<Book> = raw::query::<Book>(&format!(
        "SELECT id, title, year, note FROM frs_books WHERE year < {} ORDER BY id",
        ph(db, 1)
    ))
    .bind(1966_i32)
    .all()
    .on(db)
    .await?;
    assert_eq!(
        old.iter().map(|b| b.title.as_str()).collect::<Vec<_>>(),
        ["Dune", "Emma"]
    );
    assert_eq!(old[1].note, None);

    // Rows decode into a tuple of the column types; NULL is `Option`.
    let rows: Vec<(String, Option<String>)> =
        raw::query("SELECT title, note FROM frs_books ORDER BY year")
            .all()
            .on(db)
            .await?;
    assert_eq!(
        rows,
        [
            ("Emma".to_owned(), None),
            ("Dune".to_owned(), Some("sf".to_owned())),
            ("Ubik".to_owned(), Some("sf".to_owned())),
        ]
    );

    // `first` and `one`, with an aggregate and two binds, in the order written.
    let (n,): (i64,) = raw::query(&format!(
        "SELECT COUNT(*) FROM frs_books WHERE year > {} AND note = {}",
        ph(db, 1),
        ph(db, 2)
    ))
    .bind(1900_i32)
    .bind("sf".to_owned())
    .one()
    .on(db)
    .await?;
    assert_eq!(n, 2);
    let first: Option<(String, i32)> =
        raw::query("SELECT title, year FROM frs_books WHERE year > 3000")
            .first()
            .on(db)
            .await?;
    assert_eq!(first, None);

    // `execute` returns the rows affected; the typed API sees the change.
    let touched = raw::execute(&format!(
        "UPDATE frs_books SET note = {} WHERE year < {}",
        ph(db, 1),
        ph(db, 2)
    ))
    .bind("classic".to_owned())
    .bind(1970_i32)
    .run()
    .on(db)
    .await?;
    assert_eq!(touched, 3);
    assert_eq!(
        Book::filter(Book::note.eq("classic"))
            .count()
            .on(db)
            .await?,
        3
    );

    // A mistake in the SQL is an `Error`, not a panic.
    assert!(raw::query::<(i64,)>("SELECT nope FROM frs_books")
        .all()
        .on(db)
        .await
        .is_err());
    // Portable text: one `?` spelling on both dialects, a NULL bind, a `?` in a literal.
    let n = raw::execute("INSERT INTO frs_books (title, year, note) VALUES (?, ?, NULL)")
        .portable()
        .bind("Solaris".to_owned())
        .bind(1961_i32)
        .run()
        .on(db)
        .await?;
    assert_eq!(n, 1);
    let found: Vec<(String, Option<String>)> = raw::query(
        "SELECT title, CASE WHEN year > ? THEN 'new?' ELSE note END FROM frs_books WHERE title = ?",
    )
    .portable()
    .bind(1900_i32)
    .bind("Solaris".to_owned())
    .all()
    .on(db)
    .await?;
    assert_eq!(found, vec![("Solaris".to_owned(), Some("new?".to_owned()))]);
    Ok(())
}

#[tokio::test]
async fn raw_queries_bind_and_decode_typed() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    for statement in SQLITE_DDL {
        raw::execute(statement).run().on(&db).await?;
    }
    every_check(&db).await?;
    if let Ok(url) = crate::common::pg_test_url() {
        let db = Db::connect(&url).await?;
        for statement in POSTGRES_DDL {
            raw::execute(statement).run().on(&db).await?;
        }
        every_check(&db).await?;
        raw::execute("DROP TABLE frs_books").run().on(&db).await?;
    }
    Ok(())
}
