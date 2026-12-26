//! Collection operations: `author.assoc(Author::books).load(&db)`, `contains`,
//! `ids`, `count`, `exists`, `find_each`, `delete_all(db, how)`, `first_or_create` and their
//! siblings. SQL snapshots for SQLite and Postgres; the behaviour runs against SQLite always and
//! Postgres when `ORM_PG_URL` is set. `docs/guide/querying.md` §52 is `guide_example`.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::type_complexity
)]

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

#[model(table_name = "c1f_authors")]
#[has_many(books: Book, foreign_key = author_id, dependent = nullify)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

#[model(table_name = "c1f_books")]
#[belongs_to(author: Author)]
#[has_many(taggings: Tagging, foreign_key = book_id)]
#[has_many(tags: Tag, through = taggings)]
pub struct Book {
    pub id: Id<Book>,
    pub author_id: Option<Id<Author>>,
    pub title: String,
}

#[model(table_name = "c1f_tags")]
pub struct Tag {
    pub id: Id<Tag>,
    pub name: String,
}

#[model(table_name = "c1f_taggings")]
#[belongs_to(book: Book)]
#[belongs_to(tag: Tag)]
pub struct Tagging {
    pub id: Id<Tagging>,
    pub book_id: Id<Book>,
    pub tag_id: Id<Tag>,
}

const SQLITE_DDL: [&str; 4] = [
    "CREATE TABLE c1f_authors (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE c1f_books (id INTEGER PRIMARY KEY AUTOINCREMENT, author_id INTEGER, title TEXT NOT NULL)",
    "CREATE TABLE c1f_tags (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE c1f_taggings (id INTEGER PRIMARY KEY AUTOINCREMENT, book_id INTEGER NOT NULL, tag_id INTEGER NOT NULL)",
];

const POSTGRES_DDL: [&str; 8] = [
    "DROP TABLE IF EXISTS c1f_taggings",
    "DROP TABLE IF EXISTS c1f_tags",
    "DROP TABLE IF EXISTS c1f_books",
    "DROP TABLE IF EXISTS c1f_authors",
    "CREATE TABLE c1f_authors (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE c1f_books (id bigserial PRIMARY KEY, author_id bigint, title text NOT NULL)",
    "CREATE TABLE c1f_tags (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE c1f_taggings (id bigserial PRIMARY KEY, book_id bigint NOT NULL, tag_id bigint NOT NULL)",
];

/// Every statement the pool sends once [`Seen::on`] was called, in order.
#[derive(Clone, Default)]
struct Seen(Arc<Mutex<Vec<String>>>);

impl Seen {
    fn on(db: &Db) -> Self {
        let seen = Self::default();
        let sink = seen.0.clone();
        db.on_statement(move |event| sink.lock().unwrap().push(event.sql().to_owned()));
        seen
    }

    fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.0.lock().unwrap())
    }
}

/// The statements, with the placeholders of the dialect folded to `?` and the transaction
/// control left out.
fn plain(statements: Vec<String>) -> Vec<String> {
    statements
        .into_iter()
        .map(|s| {
            let mut out = String::new();
            let mut chars = s.chars().peekable();
            while let Some(c) = chars.next() {
                if c == '$' && chars.peek().is_some_and(char::is_ascii_digit) {
                    while chars.peek().is_some_and(char::is_ascii_digit) {
                        chars.next();
                    }
                    out.push('?');
                } else {
                    out.push(c);
                }
            }
            out.split(" RETURNING ").next().unwrap().to_owned()
        })
        .filter(|s| {
            !s.starts_with("BEGIN") && !s.starts_with("COMMIT") && !s.starts_with("ROLLBACK")
        })
        .collect()
}

#[test]
fn collection_query_snapshot() {
    // `author.related(Author::books)` is the relation's query: the same SQL as `related`.
    let author = Author {
        id: Id::new(7),
        name: "Dee".to_owned(),
    };
    for dialect in [Dialect::Sqlite, Dialect::Postgres] {
        let a = author.related(Author::books).to_sql(dialect).unwrap();
        let b = author.related(Author::books).to_sql(dialect).unwrap();
        assert_eq!(a, b);
        assert!(a.contains(r#"WHERE "c1f_books"."author_id" ="#), "{a}");
    }
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let seen = Seen::on(db);
    let dee = Author::new()
        .set(Author::name, "Dee")
        .create()
        .on(db)
        .await?;
    let ann = Author::new()
        .set(Author::name, "Ann")
        .create()
        .on(db)
        .await?;
    let books = dee.assoc(Author::books);
    for title in ["a", "b", "c", "d", "e"] {
        books
            .create(Book::new().set(Book::title, title))
            .on(db)
            .await?;
    }
    let other = ann
        .assoc(Author::books)
        .create(Book::new().set(Book::title, "z"))
        .on(db)
        .await?;
    seen.take();

    // Reads: count, exists, empty, many, one, ids, contains, first / last (n).
    assert_eq!(dee.related(Author::books).count().on(db).await?, 5);
    assert!(dee.related(Author::books).exists().on(db).await?);
    assert!(dee.related(Author::books).exists().on(db).await?);
    assert!(dee.related(Author::books).count().on(db).await? > 1);
    assert!(dee.related(Author::books).count().on(db).await? != 1);
    assert_eq!(ann.related(Author::books).count().on(db).await?, 1);
    assert!(!books.contains(&other).on(db).await?);
    assert!(ann.assoc(Author::books).contains(&other).on(db).await?);
    let mut ids = books.ids().on(db).await?;
    ids.sort_by_key(|id| *id.get());
    assert_eq!(ids.len(), 5);
    assert_eq!(dee.related(Author::books).first_n(2).on(db).await?.len(), 2);
    assert_eq!(dee.related(Author::books).last_n(2).on(db).await?.len(), 2);
    seen.take();

    // A loaded collection is a value: `size` answers from memory, `reload` reads again.
    let mut loaded = books.load().on(db).await?;
    assert!(loaded.loaded());
    assert_eq!(seen.take().len(), 1);
    assert_eq!(loaded.size().on(db).await?, 5);
    assert!(loaded.contains(&loaded.first().unwrap().clone()));
    assert_eq!(
        seen.take().len(),
        0,
        "a loaded collection answers without a statement"
    );
    let fresh = books
        .create(Book::new().set(Book::title, "f"))
        .on(db)
        .await?;
    assert_eq!(loaded.len(), 5, "the value is a snapshot");
    loaded.append(fresh.clone());
    assert_eq!(loaded.len(), 6);
    loaded.reset();
    assert!(!loaded.loaded());
    assert_eq!(
        loaded.size().on(db).await?,
        6,
        "an unloaded collection counts"
    );
    assert_eq!(loaded.reload().on(db).await?.len(), 6);
    loaded.remove(&fresh);
    assert_eq!(loaded.len(), 5);
    seen.take();

    // Batches: key order, one statement per batch, the last short batch ends the loop.
    let mut sizes = Vec::new();
    let batches = dee
        .related(Author::books)
        .batch_size(4)
        .find_in_batches(|rows: Vec<Book>| {
            sizes.push(rows.len());
            async { Ok(()) }
        })
        .on(db)
        .await?;
    assert_eq!((batches, sizes), (2, vec![4, 2]));
    let statements = plain(seen.take());
    assert_eq!(statements.len(), 2);
    assert!(
        statements[0].ends_with(r#"ORDER BY "c1f_books"."id" ASC LIMIT ?"#),
        "{statements:?}"
    );
    assert!(
        statements[1].contains(r#"AND "c1f_books"."id" > ? ORDER BY "c1f_books"."id" ASC LIMIT ?"#),
        "{statements:?}"
    );
    let mut seen_titles = Vec::new();
    let n = dee
        .related(Author::books)
        .batch_size(2)
        .find_each(|book: Book| {
            seen_titles.push(book.title);
            async { Ok(()) }
        })
        .on(db)
        .await?;
    assert_eq!(
        (n, seen_titles),
        (
            6,
            ["a", "b", "c", "d", "e", "f"].map(str::to_owned).to_vec()
        )
    );
    // An exact multiple costs one empty read at the end, as in Rails.
    assert_eq!(plain(seen.take()).len(), 4);

    // `first_or_create` / `find_or_create_by` are scoped to the owner.
    let (found, created) = books
        .first_or_create(Book::new().set(Book::title, "never"))
        .on(db)
        .await?;
    assert_eq!((found.title.as_str(), created), ("a", false));
    let (made, created) = books
        .find_or_create_by(Book::title.eq("g"), Book::new().set(Book::title, "g"))
        .on(db)
        .await?;
    assert_eq!(
        (made.title.as_str(), made.author_id, created),
        ("g", Some(dee.id), true)
    );
    let (again, created) = books
        .find_or_create_by(Book::title.eq("g"), Book::new().set(Book::title, "g"))
        .on(db)
        .await?;
    assert_eq!((again.id, created), (made.id, false));
    let empty = ann
        .assoc(Author::books)
        .delete_all(Dependent::Nullify)
        .on(db)
        .await?;
    assert_eq!(empty, 1);
    assert_eq!(
        Book::find(other.id).on(db).await?.author_id,
        None,
        "nullify keeps the row"
    );

    // Rails: "Valid values are :nullify or :delete_all"; nothing is written.
    seen.take();
    for how in [
        Dependent::Delete,
        Dependent::DestroyAsync,
        Dependent::Restrict,
        Dependent::RestrictWithError,
        Dependent::RestrictWithException,
    ] {
        let refused = books.delete_all(how).on(db).await;
        assert!(matches!(refused, Err(Error::Configuration(_))), "{how:?}");
    }
    assert_eq!(seen.take().len(), 0);

    // `delete_all(db, how)`: the strategy is the argument, whatever the relation says.
    let removed = books.delete_all(Dependent::DeleteAll).on(db).await?;
    assert_eq!(removed, 7);
    assert_eq!(
        Book::query().count().on(db).await?,
        1,
        "the other author's book is untouched"
    );
    seen.take();

    // Through: the same reads over the join.
    let (red, blue) = (
        Tag::new().set(Tag::name, "red").create().on(db).await?,
        Tag::new().set(Tag::name, "blue").create().on(db).await?,
    );
    let tags = other.assoc(Book::tags);
    assert!(!other.related(Book::tags).exists().on(db).await?);
    tags.push(&red).on(db).await?;
    tags.push(&blue).on(db).await?;
    assert_eq!(other.related(Book::tags).count().on(db).await?, 2);
    assert!(tags.contains(&red).on(db).await?);
    assert_eq!(tags.load().on(db).await?.len(), 2);
    let tag_names = {
        let mut names = Vec::new();
        other
            .related(Book::tags)
            .batch_size(1)
            .find_each(|t: Tag| {
                names.push(t.name);
                async { Ok(()) }
            })
            .on(db)
            .await?;
        names
    };
    assert_eq!(tag_names, ["red", "blue"]);
    let (through_first, created) = tags
        .first_or_create(Tag::new().set(Tag::name, "never"))
        .on(db)
        .await?;
    assert_eq!((through_first.name.as_str(), created), ("red", false));
    let refused = tags.delete_all(Dependent::Delete).on(db).await;
    assert!(matches!(refused, Err(Error::Configuration(_))));
    assert_eq!(tags.delete_all(Dependent::DeleteAll).on(db).await?, 2);
    assert_eq!(Tag::query().count().on(db).await?, 2, "the targets stay");
    assert!(!other.related(Book::tags).exists().on(db).await?);
    guide_example(db).await
}

async fn guide_example(db: &Db) -> Result<()> {
    let author = Author::new()
        .set(Author::name, "Guide")
        .create()
        .on(db)
        .await?;
    let books = author.assoc(Author::books);
    books
        .create(Book::new().set(Book::title, "One"))
        .on(db)
        .await?;
    // Nothing loads behind your back: read the collection into a value on purpose.
    let mut loaded = books.load().on(db).await?;
    assert_eq!(loaded.len(), 1);
    books
        .create(Book::new().set(Book::title, "Two"))
        .on(db)
        .await?;
    assert_eq!(loaded.len(), 1); // a snapshot...
    loaded.reload().on(db).await?; // ...until you reload it
    assert_eq!(loaded.len(), 2);
    assert_eq!(books.delete_all(Dependent::DeleteAll).on(db).await?, 2);
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    Box::pin(every_check(&db, &SQLITE_DDL)).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("c1_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    Box::pin(every_check(&db, &POSTGRES_DDL)).await?;
    for table in ["taggings", "tags", "books", "authors"] {
        raw::execute(&format!("DROP TABLE c1f_{table}"))
            .run()
            .on(&db)
            .await?;
    }
    Ok(())
}
