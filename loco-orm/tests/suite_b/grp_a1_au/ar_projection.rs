//! `#[derive(Row)]` with `raw::query::<T>` and `#[projection(M)]` with `select_as` (D1336): a
//! named struct instead of a tuple for a raw or a typed select. SQLite always, Postgres when
//! `ORM_PG_URL` is set. Guide `querying.md` §354.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::sql::*;

#[model(table_name = "pj_books")]
pub struct Book {
    pub id: Id<Book>,
    pub title: String,
    pub genre: String,
    pub pages: i64,
    pub subtitle: Option<String>,
}

/// Fields are columns of `Book` of the same name and type.
#[projection(Book)]
#[derive(Debug, PartialEq, Eq)]
pub struct BookLine {
    pub id: Id<Book>,
    pub title: String,
    pub subtitle: Option<String>,
}

/// A field can be an expression instead of the column of its name.
#[projection(Book)]
#[derive(Debug, PartialEq, Eq)]
pub struct GenreStat {
    #[select(Book::genre)]
    pub genre: String,
    #[select(count())]
    pub books: i64,
    #[select(max(Book::pages))]
    pub longest: Option<i64>,
}

/// Read by column name, in any order, with fewer fields than columns.
#[derive(Row, Debug, PartialEq, Eq)]
pub struct Bestseller {
    pub title: String,
    #[row(rename = "sold")]
    pub copies: i64,
    pub subtitle: Option<String>,
}

async fn run(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    for (title, genre, pages, subtitle) in [
        ("Dune", "scifi", 600_i64, Some("Book One")),
        ("Emma", "classic", 400, None),
        ("Solaris", "scifi", 250, None),
    ] {
        let mut draft = Book::new()
            .set(Book::title, title)
            .set(Book::genre, genre)
            .set(Book::pages, pages);
        if let Some(subtitle) = subtitle {
            draft = draft.set(Book::subtitle, subtitle);
        }
        draft.create().on(db).await?;
    }

    // `derive(Row)`: by name, a renamed column, an `Option` for NULL; all/first/one/optional.
    let sql = "SELECT subtitle, pages AS sold, title, 'ignored' AS extra FROM pj_books ORDER BY pages DESC";
    let rows = raw::query::<Bestseller>(sql).all().on(db).await?;
    assert_eq!(
        rows[0],
        Bestseller {
            title: "Dune".into(),
            copies: 600,
            subtitle: Some("Book One".into())
        }
    );
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[2].subtitle, None);
    let first = raw::query::<Bestseller>(sql)
        .first()
        .on(db)
        .await?
        .expect("row");
    assert_eq!(first.title, "Dune");
    let one = raw::query::<Bestseller>(
        "SELECT title, pages AS sold, subtitle FROM pj_books WHERE title = ?",
    )
    .portable()
    .bind("Emma".to_owned())
    .one()
    .on(db)
    .await?;
    assert_eq!(one.copies, 400);
    let none = raw::query::<Bestseller>(
        "SELECT title, pages AS sold, subtitle FROM pj_books WHERE title = ?",
    )
    .portable()
    .bind("Nope".to_owned())
    .first()
    .on(db)
    .await?;
    assert!(none.is_none());
    assert!(matches!(
        raw::query::<Bestseller>("SELECT title, pages AS sold, subtitle FROM pj_books WHERE 1 = 0")
            .one()
            .on(db)
            .await,
        Err(Error::NotFound { .. })
    ));

    // A column the statement does not return names itself.
    let error = raw::query::<Bestseller>("SELECT title, subtitle FROM pj_books")
        .all()
        .on(db)
        .await
        .unwrap_err();
    let text = error.to_string();
    assert!(
        text.contains("Bestseller") && text.contains("sold"),
        "{text}"
    );

    // A NULL in a column the struct reads as non-Option names the column.
    let error = raw::query::<Bestseller>(
        "SELECT subtitle AS title, pages AS sold, subtitle FROM pj_books WHERE title = 'Emma'",
    )
    .all()
    .on(db)
    .await
    .unwrap_err();
    assert!(error.to_string().contains("title"), "{error}");

    // `select_as`: the struct's columns in field order, rows read into it.
    let lines: Vec<BookLine> = Book::query()
        .order(Book::title)
        .select_as::<BookLine>()
        .all()
        .on(db)
        .await?;
    assert_eq!(lines.len(), 3);
    assert_eq!(lines[0].title, "Dune");
    assert_eq!(lines[0].subtitle.as_deref(), Some("Book One"));
    assert_eq!(lines[1].subtitle, None);
    let sql = Book::query().select_as::<BookLine>().to_sql(db.dialect())?;
    assert!(
        sql.contains("\"id\"") && sql.contains("\"title\"") && !sql.contains("\"pages\""),
        "{sql}"
    );

    // It chains like `select`: filters, order, limit and the terminals.
    let first = Book::filter(Book::genre.eq("scifi"))
        .order(Book::pages.desc())
        .select_as::<BookLine>()
        .first()
        .on(db)
        .await?
        .expect("row");
    assert_eq!(first.title, "Dune");

    // Expressions and aggregates through a grouped query.
    let stats: Vec<GenreStat> = Book::query()
        .group(Book::genre)
        .order(Book::genre)
        .select_as::<GenreStat>()
        .all()
        .on(db)
        .await?;
    assert_eq!(
        stats,
        [
            GenreStat {
                genre: "classic".into(),
                books: 1,
                longest: Some(400)
            },
            GenreStat {
                genre: "scifi".into(),
                books: 2,
                longest: Some(600)
            },
        ]
    );
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    run(
        &db,
        &["CREATE TABLE pj_books (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL, genre TEXT NOT NULL, pages INTEGER NOT NULL, subtitle TEXT)"],
    )
    .await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("ar_projection: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    run(
        &db,
        &[
            "DROP TABLE IF EXISTS pj_books",
            "CREATE TABLE pj_books (id bigserial PRIMARY KEY, title text NOT NULL, genre text NOT NULL, pages bigint NOT NULL, subtitle text)",
        ],
    )
    .await?;
    raw::execute("DROP TABLE pj_books").run().on(&db).await?;
    Ok(())
}
