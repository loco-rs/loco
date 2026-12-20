//! Composite primary keys (unit CK, D187): `#[model(primary_key = (a, b))]`, SPEC §2.2. The key of such a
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
#[model(table_name = "d187_books", primary_key = (author_id, id))]
pub struct Book {
    pub author_id: i64,
    pub id: i64,
    pub title: String,
    pub pages: Option<i32>,
}

/// Three components, with a typed id as one of them.
#[model(table_name = "d187_slots", primary_key = (room, day, hour))]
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

/// The statements the block sent, in order.
async fn sent<T>(
    log: &Arc<Mutex<Vec<String>>>,
    block: impl std::future::IntoFuture<Output = Result<T>>,
) -> Result<(T, Vec<String>)> {
    log.lock().unwrap().clear();
    let value = block.await?;
    Ok((value, log.lock().unwrap().clone()))
}

/// `a = ? AND b = ?` for one key, `(a = ? AND b = ?) OR (..)` for several (Rails' text), on
/// `find`, `find_many`, `filter_keys`, `update` (the WHERE names the OLD key even when the
/// write changes a key column), `reload`, `delete` and `delete_all`.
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
    let select = r#"SELECT "d187_books"."author_id", "d187_books"."id", "d187_books"."title", "d187_books"."pages" FROM "d187_books""#;
    let both = |first: usize| {
        format!(
            r#""d187_books"."author_id" = {} AND "d187_books"."id" = {}"#,
            ph(first),
            ph(first + 1)
        )
    };
    let book = Book::new()
        .set(Book::author_id, 5)
        .set(Book::id, 6)
        .set(Book::title, "Sql")
        .create()
        .on(db)
        .await?;
    Book::new()
        .set(Book::author_id, 5)
        .set(Book::id, 7)
        .set(Book::title, "Sql 2")
        .create()
        .on(db)
        .await?;

    let (_, find) = sent(&log, Book::find((5, 6)).on(db)).await?;
    assert_eq!(
        find,
        [format!("{select} WHERE {} LIMIT {}", both(1), ph(3))]
    );

    let (_, many) = sent(&log, Book::find_many([(5, 6), (5, 7)]).on(db)).await?;
    assert_eq!(
        many,
        [format!("{select} WHERE (({}) OR ({}))", both(1), both(3))]
    );

    let (_, keyed) = sent(&log, Book::query().filter_keys([(5, 6)]).all().on(db)).await?;
    assert_eq!(keyed, [format!("{select} WHERE {}", both(1))]);

    let (_, reload) = sent(&log, book.reload().on(db)).await?;
    assert_eq!(
        reload,
        [format!("{select} WHERE {} LIMIT {}", both(1), ph(3))]
    );

    // The key column changes (id 6 -> 8): SET names the new value, WHERE the key it was read with.
    let (moved, update) =
        sent(&log, book.clone().change().set(Book::id, 8).update().on(db)).await?;
    assert_eq!(moved.key().0, (5, 8));
    assert_eq!(
        update,
        [format!(
            r#"UPDATE "d187_books" SET "id" = {} WHERE {}"#,
            ph(1),
            both(2)
        )]
    );

    let ((), delete) = sent(&log, moved.destroy().on(db)).await?;
    assert_eq!(
        delete,
        [format!(r#"DELETE FROM "d187_books" WHERE {}"#, both(1))]
    );

    let (_, many_delete) = sent(
        &log,
        Book::query()
            .filter_keys([(5, 7), (5, 9)])
            .delete_all()
            .on(db),
    )
    .await?;
    assert_eq!(
        many_delete,
        [format!(
            r#"DELETE FROM "d187_books" WHERE (({}) OR ({}))"#,
            both(1),
            both(3)
        )]
    );
    Ok(())
}

/// `filter_keys` composes with other conditions without losing precedence, takes an empty list
/// as no row, and deletes through `delete_all`.
async fn guide_filter_keys(db: &Db) -> Result<()> {
    Book::new()
        .set(Book::author_id, 1)
        .set(Book::id, 1)
        .set(Book::title, "A")
        .create()
        .on(db)
        .await?;
    Book::new()
        .set(Book::author_id, 1)
        .set(Book::id, 2)
        .set(Book::title, "B")
        .create()
        .on(db)
        .await?;
    Book::new()
        .set(Book::author_id, 2)
        .set(Book::id, 1)
        .set(Book::title, "A")
        .create()
        .on(db)
        .await?;
    assert_eq!(
        Book::query()
            .filter_keys(Vec::<(i64, i64)>::new())
            .all()
            .on(db)
            .await?,
        Vec::<Book>::new()
    );
    // Key (1, 2) is listed but its title is B: without the parentheses around the key list,
    // `title = A AND k1 OR k2` would return it.
    let rows = Book::filter(Book::title.eq("A"))
        .filter_keys([(1, 2), (1, 1)])
        .order(Book::author_id.asc())
        .order(Book::id.asc())
        .all()
        .on(db)
        .await?;
    let keys: Vec<(i64, i64)> = rows.iter().map(|b| b.key().0).collect();
    assert_eq!(keys, [(1, 1)]);
    let none = Book::filter(Book::title.eq("A"))
        .filter_keys([(1, 2)])
        .all()
        .on(db)
        .await?;
    assert_eq!(none, Vec::<Book>::new());
    let deleted = Book::query()
        .filter_keys([(1, 2), (2, 1)])
        .delete_all()
        .on(db)
        .await?;
    assert_eq!(deleted, 2);
    let left: Vec<(i64, i64)> = Book::query()
        .ids()
        .on(db)
        .await?
        .iter()
        .map(|k| k.0)
        .collect();
    assert_eq!(left, [(1, 1)]);
    Book::query()
        .filter_keys([(1, 1)])
        .delete_all()
        .on(db)
        .await?;
    Ok(())
}

async fn guide_composite_keys(db: &Db) -> Result<()> {
    // `create` takes every key component: they are plain required columns.
    let a = Book::new()
        .set(Book::author_id, 1)
        .set(Book::id, 1)
        .set(Book::title, "Alpha")
        .create()
        .on(db)
        .await?;
    let b = Book::new()
        .set(Book::author_id, 1)
        .set(Book::id, 2)
        .set(Book::title, "Beta")
        .create()
        .on(db)
        .await?;
    let c = Book::new()
        .set(Book::author_id, 2)
        .set(Book::id, 1)
        .set(Book::title, "Gamma")
        .set(Book::pages, Some(30))
        .create()
        .on(db)
        .await?;
    assert_eq!(a.key().0, (1, 1));
    assert_eq!(c.pages, Some(30));
    // `find`: `(author_id, id) = (?, ?)`; the same id under another author is another row.
    assert_eq!(Book::find((1, 2)).on(db).await?.title, "Beta");
    assert_eq!(Book::find((2, 1)).on(db).await?.title, "Gamma");
    assert!(matches!(
        Book::find((2, 2)).on(db).await,
        Err(Error::NotFound { .. })
    ));
    // `find_many`: in the order given, a repeated key is one row (Rails ids.uniq), a missing key is NotFound.
    let many = Book::find_many([(2, 1), (1, 1), (2, 1)]).on(db).await?;
    let titles: Vec<&str> = many.iter().map(|b| b.title.as_str()).collect();
    assert_eq!(titles, ["Gamma", "Alpha"]);
    assert!(matches!(
        Book::find_many([(1, 1), (9, 9)]).on(db).await,
        Err(Error::NotFound { .. })
    ));
    assert_eq!(
        Book::find_many(Vec::<(i64, i64)>::new()).on(db).await?,
        Vec::<Book>::new()
    );
    // `contains`, `ids` and the query-level `find`.
    assert!(Book::query().contains((1, 2)).on(db).await?);
    assert!(!Book::query().contains((2, 2)).on(db).await?);
    assert!(
        !Book::filter(Book::author_id.eq(2))
            .contains((1, 2))
            .on(db)
            .await?
    );
    assert_eq!(
        Book::query()
            .order(Book::author_id.asc())
            .order(Book::id.asc())
            .ids()
            .on(db)
            .await?,
        [
            CompositeKey((1, 1)),
            CompositeKey((1, 2)),
            CompositeKey((2, 1))
        ]
    );
    assert_eq!(
        Book::filter(Book::pages.is_null())
            .find((1, 1))
            .on(db)
            .await?
            .title,
        "Alpha"
    );
    // `update` writes by the whole key; `reload` reads it back.
    let renamed = b
        .clone()
        .change()
        .set(Book::title, "Beta 2")
        .update()
        .on(db)
        .await?;
    assert_eq!(renamed.title, "Beta 2");
    assert_eq!(b.reload().on(db).await?.title, "Beta 2");
    assert_eq!(Book::find((2, 1)).on(db).await?.title, "Gamma");
    // The key columns are writable too (Rails allows assigning a composite key).
    let moved = a.change().set(Book::id, 7).update().on(db).await?;
    assert_eq!(moved.key().0, (1, 7));
    assert_eq!(Book::find((1, 7)).on(db).await?.title, "Alpha");
    assert!(matches!(
        Book::find((1, 1)).on(db).await,
        Err(Error::NotFound { .. })
    ));
    // `delete` removes one row, not every row sharing a component.
    moved.destroy().on(db).await?;
    assert_eq!(Book::query().count().on(db).await?, 2);
    assert_eq!(
        Book::query()
            .order(Book::author_id.asc())
            .order(Book::id.asc())
            .ids()
            .on(db)
            .await?,
        [CompositeKey((1, 2)), CompositeKey((2, 1))]
    );
    // `first`/`last` order by every key column, and the batch walk resumes with `(a, b) > (?, ?)`.
    assert_eq!(
        Book::query().first().on(db).await?.map(|b| b.key()),
        Some(CompositeKey((1, 2)))
    );
    assert_eq!(
        Book::query().last().on(db).await?.map(|b| b.key()),
        Some(CompositeKey((2, 1)))
    );
    Book::new()
        .set(Book::author_id, 1)
        .set(Book::id, 9)
        .set(Book::title, "Delta")
        .create()
        .on(db)
        .await?;
    let mut seen = Vec::new();
    Book::query()
        .batch_size(1)
        .find_each(async |book| {
            seen.push(book.key());
            Ok(())
        })
        .on(db)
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
    Slot::new()
        .set(Slot::room, "A")
        .set(Slot::day, 1)
        .set(Slot::hour, 9)
        .create()
        .on(db)
        .await?;
    Slot::new()
        .set(Slot::room, "A")
        .set(Slot::day, 1)
        .set(Slot::hour, 10)
        .set(Slot::note, "lunch")
        .create()
        .on(db)
        .await?;
    let found = Slot::find(("A".to_owned(), 1, 10)).on(db).await?;
    assert_eq!(found.note.as_deref(), Some("lunch"));
    assert_eq!(found.key().0, ("A".to_owned(), 1, 10));
    assert!(
        Slot::query()
            .contains(("A".to_owned(), 1, 9))
            .on(db)
            .await?
    );
    assert!(
        !Slot::query()
            .contains(("B".to_owned(), 1, 9))
            .on(db)
            .await?
    );
    // A duplicate key is a database error, not a second row.
    let again = Slot::new()
        .set(Slot::room, "A")
        .set(Slot::day, 1)
        .set(Slot::hour, 9)
        .create()
        .on(db)
        .await;
    assert!(matches!(again, Err(Error::UniqueViolation(_))), "{again:?}");
    Ok(())
}

async fn every_check(db: &Db, ddl: &[&str], dialect: Dialect) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    guide_sql(db, dialect).await?;
    guide_filter_keys(db).await?;
    Box::pin(guide_composite_keys(db)).await?;
    guide_three_components(db).await?;
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    Box::pin(every_check(&db, &SQLITE_DDL, Dialect::Sqlite)).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("d187_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    Box::pin(every_check(&db, &POSTGRES_DDL, Dialect::Postgres)).await?;
    raw::execute("DROP TABLE d187_books").run().on(&db).await?;
    raw::execute("DROP TABLE d187_slots").run().on(&db).await?;
    Ok(())
}
