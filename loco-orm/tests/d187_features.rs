//! Composite primary keys (unit CK, D187): `#[model(key = (a, b))]`, SPEC §2.2. The key of such a
//! model is the tuple of its field types; `find`, `find_many`, `contains`, `ids`, `reload`,
//! `update`, `delete` and the batch walks address a row by `a = ? AND b = ?`. SQLite always,
//! Postgres when `ORM_PG_URL` is set. `docs/guide/querying.md` §89 is `guide_composite_keys`.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;
use std::sync::{Arc, Mutex};

/// Rails `Cpk::Book`: keyed by `(author_id, id)`.
#[model(table = "d187_books", key = (author_id, id))]
pub struct Book {
    pub author_id: i64,
    pub id: i64,
    pub title: String,
    pub pages: Option<i32>,
}

/// Three components, with a typed id as one of them.
#[model(table = "d187_slots", key = (room, day, hour))]
pub struct Slot {
    pub room: String,
    pub day: i32,
    pub hour: i16,
    pub note: Option<String>,
}

const SQLITE_DDL: [&str; 2] = [
    "CREATE TABLE d187_books (author_id INTEGER NOT NULL, id INTEGER NOT NULL, title TEXT NOT NULL, pages INTEGER, PRIMARY KEY (author_id, id))",
    "CREATE TABLE d187_slots (room TEXT NOT NULL, day INTEGER NOT NULL, hour INTEGER NOT NULL, note TEXT, PRIMARY KEY (room, day, hour))",
];
const POSTGRES_DDL: [&str; 4] = [
    "DROP TABLE IF EXISTS d187_books",
    "DROP TABLE IF EXISTS d187_slots",
    "CREATE TABLE d187_books (author_id bigint NOT NULL, id bigint NOT NULL, title text NOT NULL, pages integer, PRIMARY KEY (author_id, id))",
    "CREATE TABLE d187_slots (room text NOT NULL, day integer NOT NULL, hour smallint NOT NULL, note text, PRIMARY KEY (room, day, hour))",
];

/// The statements `find`, `find_many` and `update` send: `a = ? AND b = ?` and, for several keys, `(a = ? AND b = ?) OR (..)` (Rails' text).
async fn guide_sql(db: &Db, dialect: Dialect) -> Result<()> {
    let log = Arc::new(Mutex::new(Vec::new()));
    let hook = Arc::clone(&log);
    db.on_statement(move |event| hook.lock().unwrap().push(event.sql().to_owned()));
    let ph = |n: usize| {
        if dialect == Dialect::Sqlite {
            "?".to_owned()
        } else {
            format!("${n}")
        }
    };
    Book::new()
        .author_id(5)
        .id(6)
        .title("Sql")
        .create(db)
        .await?;
    log.lock().unwrap().clear();
    Book::find((5, 6), db).await?;
    let find = log.lock().unwrap().clone();
    assert_eq!(
        find,
        [format!(
            r#"SELECT "d187_books"."author_id", "d187_books"."id", "d187_books"."title", "d187_books"."pages" FROM "d187_books" WHERE "d187_books"."author_id" = {} AND "d187_books"."id" = {} LIMIT {}"#,
            ph(1),
            ph(2),
            ph(3)
        )]
    );
    log.lock().unwrap().clear();
    Book::new()
        .author_id(5)
        .id(7)
        .title("Sql 2")
        .create(db)
        .await?;
    log.lock().unwrap().clear();
    Book::find_many([(5, 6), (5, 7)], db).await?;
    let many = log.lock().unwrap().clone();
    assert_eq!(
        many,
        [format!(
            r#"SELECT "d187_books"."author_id", "d187_books"."id", "d187_books"."title", "d187_books"."pages" FROM "d187_books" WHERE ("d187_books"."author_id" = {} AND "d187_books"."id" = {}) OR ("d187_books"."author_id" = {} AND "d187_books"."id" = {})"#,
            ph(1),
            ph(2),
            ph(3),
            ph(4)
        )]
    );
    Book::find((5, 6), db).await?.delete(db).await?;
    Book::find((5, 7), db).await?.delete(db).await?;
    Ok(())
}

async fn guide_composite_keys(db: &Db) -> Result<()> {
    // `create` takes every key component: they are plain required columns.
    let a = Book::new()
        .author_id(1)
        .id(1)
        .title("Alpha")
        .create(db)
        .await?;
    let b = Book::new()
        .author_id(1)
        .id(2)
        .title("Beta")
        .create(db)
        .await?;
    let c = Book::new()
        .author_id(2)
        .id(1)
        .title("Gamma")
        .pages(Some(30))
        .create(db)
        .await?;
    assert_eq!(a.key().0, (1, 1));
    assert_eq!(c.pages, Some(30));
    // `find`: `(author_id, id) = (?, ?)`; the same id under another author is another row.
    assert_eq!(Book::find((1, 2), db).await?.title, "Beta");
    assert_eq!(Book::find((2, 1), db).await?.title, "Gamma");
    assert!(matches!(
        Book::find((2, 2), db).await,
        Err(Error::NotFound { .. })
    ));
    // `find_many`: in the order given, a duplicate gives the row twice, a missing key is NotFound.
    let many = Book::find_many([(2, 1), (1, 1), (2, 1)], db).await?;
    let titles: Vec<&str> = many.iter().map(|b| b.title.as_str()).collect();
    assert_eq!(titles, ["Gamma", "Alpha", "Gamma"]);
    assert!(matches!(
        Book::find_many([(1, 1), (9, 9)], db).await,
        Err(Error::NotFound { .. })
    ));
    assert_eq!(
        Book::find_many(Vec::<(i64, i64)>::new(), db).await?,
        Vec::<Book>::new()
    );
    // `contains`, `ids` and the query-level `find`.
    assert!(Book::query().contains((1, 2), db).await?);
    assert!(!Book::query().contains((2, 2), db).await?);
    assert!(
        !Book::filter(Book::author_id.eq(2))
            .contains((1, 2), db)
            .await?
    );
    assert_eq!(
        Book::query()
            .order_by(Book::author_id.asc())
            .order_by(Book::id.asc())
            .ids(db)
            .await?,
        [
            CompositeKey((1, 1)),
            CompositeKey((1, 2)),
            CompositeKey((2, 1))
        ]
    );
    assert_eq!(
        Book::filter(Book::pages.is_null())
            .find((1, 1), db)
            .await?
            .title,
        "Alpha"
    );
    // `update` writes by the whole key; `reload` reads it back.
    let renamed = b.clone().change().title("Beta 2").update(db).await?;
    assert_eq!(renamed.title, "Beta 2");
    assert_eq!(b.reload(db).await?.title, "Beta 2");
    assert_eq!(Book::find((2, 1), db).await?.title, "Gamma");
    // The key columns are writable too (Rails allows assigning a composite key).
    let moved = a.change().id(7).update(db).await?;
    assert_eq!(moved.key().0, (1, 7));
    assert_eq!(Book::find((1, 7), db).await?.title, "Alpha");
    assert!(matches!(
        Book::find((1, 1), db).await,
        Err(Error::NotFound { .. })
    ));
    // `delete` removes one row, not every row sharing a component.
    moved.delete(db).await?;
    assert_eq!(Book::query().count(db).await?, 2);
    assert_eq!(
        Book::query()
            .order_by(Book::author_id.asc())
            .order_by(Book::id.asc())
            .ids(db)
            .await?,
        [CompositeKey((1, 2)), CompositeKey((2, 1))]
    );
    // `first`/`last` order by every key column, and the batch walk resumes with `(a, b) > (?, ?)`.
    assert_eq!(
        Book::query().first(db).await?.map(|b| b.key()),
        Some(CompositeKey((1, 2)))
    );
    assert_eq!(
        Book::query().last(db).await?.map(|b| b.key()),
        Some(CompositeKey((2, 1)))
    );
    Book::new()
        .author_id(1)
        .id(9)
        .title("Delta")
        .create(db)
        .await?;
    let mut seen = Vec::new();
    Book::query()
        .find_each(1, db, async |book| {
            seen.push(book.key());
            Ok(())
        })
        .await?;
    assert_eq!(
        seen,
        [
            CompositeKey((1, 2)),
            CompositeKey((1, 9)),
            CompositeKey((2, 1))
        ]
    );
    assert_eq!(
        Book::query_constraints_list(),
        Some(&["author_id", "id"][..])
    );
    Ok(())
}

async fn guide_three_components(db: &Db) -> Result<()> {
    Slot::new().room("A").day(1).hour(9).create(db).await?;
    Slot::new()
        .room("A")
        .day(1)
        .hour(10)
        .note("lunch")
        .create(db)
        .await?;
    let found = Slot::find(("A".to_owned(), 1, 10), db).await?;
    assert_eq!(found.note.as_deref(), Some("lunch"));
    assert_eq!(found.key().0, ("A".to_owned(), 1, 10));
    assert!(Slot::query().contains(("A".to_owned(), 1, 9), db).await?);
    assert!(!Slot::query().contains(("B".to_owned(), 1, 9), db).await?);
    // A duplicate key is a database error, not a second row.
    let again = Slot::new().room("A").day(1).hour(9).create(db).await;
    assert!(matches!(again, Err(Error::UniqueViolation(_))), "{again:?}");
    Ok(())
}

async fn every_check(db: &Db, ddl: &[&str], dialect: Dialect) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run(db).await?;
    }
    guide_sql(db, dialect).await?;
    guide_composite_keys(db).await?;
    guide_three_components(db).await?;
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL, Dialect::Sqlite).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = std::env::var("ORM_PG_URL") else {
        eprintln!("d187_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL, Dialect::Postgres).await?;
    raw::execute("DROP TABLE d187_books").run(&db).await?;
    raw::execute("DROP TABLE d187_slots").run(&db).await?;
    Ok(())
}
