//! Association writers: `author.assoc(Author::books).create(new, &db)` and
//! its siblings. SQL snapshots for SQLite and Postgres; the behaviour runs against SQLite
//! always and Postgres when `ORM_PG_URL` is set. `docs/guide/querying.md` §48 is
//! `guide_example`.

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

#[model(table_name = "w1f_authors")]
#[has_many(books: Book, foreign_key = author_id, dependent = nullify)]
#[has_many(notes: Note, foreign_key = author_id, dependent = delete)]
#[has_one(profile: Profile, foreign_key = author_id, dependent = delete)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

#[model(table_name = "w1f_books")]
#[belongs_to(author: Author)]
#[has_many(taggings: Tagging, foreign_key = book_id)]
#[has_many(tags: Tag, through = taggings)]
pub struct Book {
    pub id: Id<Book>,
    pub author_id: Option<Id<Author>>,
    pub title: String,
}

#[model(table_name = "w1f_notes")]
pub struct Note {
    pub id: Id<Note>,
    pub author_id: Option<Id<Author>>,
    pub body: String,
}

#[model(table_name = "w1f_profiles")]
pub struct Profile {
    pub id: Id<Profile>,
    pub author_id: Option<Id<Author>>,
    pub bio: String,
}

#[model(table_name = "w1f_tags")]
pub struct Tag {
    pub id: Id<Tag>,
    pub name: String,
}

#[model(table_name = "w1f_taggings")]
#[belongs_to(book: Book)]
#[belongs_to(tag: Tag)]
pub struct Tagging {
    pub id: Id<Tagging>,
    pub book_id: Id<Book>,
    pub tag_id: Id<Tag>,
}

const SQLITE_DDL: [&str; 6] = [
    "CREATE TABLE w1f_authors (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE w1f_books (id INTEGER PRIMARY KEY AUTOINCREMENT, author_id INTEGER, title TEXT NOT NULL)",
    "CREATE TABLE w1f_notes (id INTEGER PRIMARY KEY AUTOINCREMENT, author_id INTEGER, body TEXT NOT NULL)",
    "CREATE TABLE w1f_profiles (id INTEGER PRIMARY KEY AUTOINCREMENT, author_id INTEGER, bio TEXT NOT NULL)",
    "CREATE TABLE w1f_tags (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE w1f_taggings (id INTEGER PRIMARY KEY AUTOINCREMENT, book_id INTEGER NOT NULL, tag_id INTEGER NOT NULL)",
];

const POSTGRES_DDL: [&str; 12] = [
    "DROP TABLE IF EXISTS w1f_taggings",
    "DROP TABLE IF EXISTS w1f_tags",
    "DROP TABLE IF EXISTS w1f_profiles",
    "DROP TABLE IF EXISTS w1f_notes",
    "DROP TABLE IF EXISTS w1f_books",
    "DROP TABLE IF EXISTS w1f_authors",
    "CREATE TABLE w1f_authors (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE w1f_books (id bigserial PRIMARY KEY, author_id bigint, title text NOT NULL)",
    "CREATE TABLE w1f_notes (id bigserial PRIMARY KEY, author_id bigint, body text NOT NULL)",
    "CREATE TABLE w1f_profiles (id bigserial PRIMARY KEY, author_id bigint, bio text NOT NULL)",
    "CREATE TABLE w1f_tags (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE w1f_taggings (id bigserial PRIMARY KEY, book_id bigint NOT NULL, tag_id bigint NOT NULL)",
];

/// Every statement the pool sends once [`Seen::start`] was called, in order.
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

/// The statements, with the placeholders of the dialect folded to `?`.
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

async fn titles(author: &Author, db: &Db) -> Result<Vec<String>> {
    Ok(author
        .related(Author::books)
        .order(Book::id)
        .all()
        .on(db)
        .await?
        .into_iter()
        .map(|b| b.title)
        .collect())
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let seen = Seen::on(db);
    let ann = Author::new()
        .set(Author::name, "Ann")
        .create()
        .on(db)
        .await?;
    let bob = Author::new()
        .set(Author::name, "Bob")
        .create()
        .on(db)
        .await?;
    seen.take();

    // has_many create: the child is stored with the owner's key.
    let rust = ann
        .assoc(Author::books)
        .create(Book::new().set(Book::title, "Rust"))
        .on(db)
        .await?;
    assert_eq!(rust.author_id, Some(ann.id));
    assert_eq!(
        plain(seen.take()),
        [r#"INSERT INTO "w1f_books" ("author_id", "title") VALUES (?, ?)"#]
    );

    // build is a row with the key set; `create` stores it.
    let built = ann
        .assoc(Author::books)
        .build(Book::new().set(Book::title, "SQL"));
    let sql_book = built.create().on(db).await?;
    assert_eq!(sql_book.author_id, Some(ann.id));
    assert_eq!(titles(&ann, db).await?, ["Rust", "SQL"]);

    // push re-parents a stored row.
    let loose = Book::new()
        .set(Book::title, "Loose")
        .create()
        .on(db)
        .await?;
    seen.take();
    let loose = ann.assoc(Author::books).push(&loose).on(db).await?;
    assert_eq!(loose.author_id, Some(ann.id));
    assert_eq!(
        plain(seen.take()),
        [r#"UPDATE "w1f_books" SET "author_id" = ? WHERE "w1f_books"."id" = ?"#]
    );

    // delete honours `dependent = nullify`: the row stays, without its owner.
    assert_eq!(ann.assoc(Author::books).delete(&loose).on(db).await?, 1);
    let loose = Book::find(loose.id).on(db).await?;
    assert_eq!(loose.author_id, None);
    // destroy removes the row: `child.destroy(db)` (no `destroy` on the proxy).
    sql_book.destroy().on(db).await?;
    assert_eq!(titles(&ann, db).await?, ["Rust"]);

    // replace and set_ids: exactly the given rows belong to the owner afterwards.
    let go = Book::new().set(Book::title, "Go").create().on(db).await?;
    let c = Book::new().set(Book::title, "C").create().on(db).await?;
    ann.assoc(Author::books)
        .replace(&[go.clone(), c.clone()])
        .on(db)
        .await?;
    assert_eq!(titles(&ann, db).await?, ["Go", "C"]);
    assert_eq!(Book::find(rust.id).on(db).await?.author_id, None);
    ann.assoc(Author::books)
        .set_ids([rust.id, c.id])
        .on(db)
        .await?;
    assert_eq!(titles(&ann, db).await?, ["Rust", "C"]);
    // an unknown id is NotFound and changes nothing.
    let missing = ann
        .assoc(Author::books)
        .set_ids([rust.id, Id::new(9999)])
        .on(db)
        .await;
    assert!(matches!(missing, Err(Error::NotFound { .. })));
    assert_eq!(titles(&ann, db).await?, ["Rust", "C"]);

    // clear nullifies; the rows stay.
    assert_eq!(ann.assoc(Author::books).clear().on(db).await?, 2);
    assert_eq!(titles(&ann, db).await?, Vec::<String>::new());
    assert_eq!(Book::query().count().on(db).await?, 4);

    // dependent = delete: clear deletes.
    ann.assoc(Author::notes)
        .create(Note::new().set(Note::body, "n1"))
        .on(db)
        .await?;
    ann.assoc(Author::notes)
        .create(Note::new().set(Note::body, "n2"))
        .on(db)
        .await?;
    assert_eq!(ann.assoc(Author::notes).clear().on(db).await?, 2);
    assert_eq!(Note::query().count().on(db).await?, 0);

    // has_one: set replaces; the previous one goes by `dependent = delete`.
    let first = ann
        .assoc(Author::profile)
        .create(Profile::new().set(Profile::bio, "first"))
        .on(db)
        .await?;
    assert_eq!(first.author_id, Some(ann.id));
    let second = Profile::new()
        .set(Profile::bio, "second")
        .create()
        .on(db)
        .await?;
    seen.take();
    ann.assoc(Author::profile).set(&second).on(db).await?;
    assert_eq!(
        plain(seen.take()),
        [
            r#"SELECT "w1f_profiles"."id", "w1f_profiles"."author_id", "w1f_profiles"."bio" FROM "w1f_profiles" WHERE "w1f_profiles"."author_id" = ? ORDER BY "w1f_profiles"."id" ASC LIMIT ?"#.to_owned(),
            r#"DELETE FROM "w1f_profiles" WHERE "w1f_profiles"."id" = ?"#.to_owned(),
            r#"UPDATE "w1f_profiles" SET "author_id" = ? WHERE "w1f_profiles"."id" = ?"#.to_owned(),
        ]
    );
    assert_eq!(Profile::query().count().on(db).await?, 1);
    assert!(ann.assoc(Author::profile).clear().on(db).await?);
    assert_eq!(Profile::query().count().on(db).await?, 0);

    // belongs_to: set stores the key, clear nulls it.
    let book = Book::find(rust.id).on(db).await?;
    let book = book.assoc(Book::author).set(&bob).on(db).await?;
    assert_eq!(book.author_id, Some(bob.id));
    let book = book.assoc(Book::author).clear().on(db).await?;
    assert_eq!(book.author_id, None);
    let (book, author) = book
        .assoc(Book::author)
        .create(Author::new().set(Author::name, "Cy"))
        .on(db)
        .await?;
    assert_eq!(book.author_id, Some(author.id));

    // has_many through: create makes the row and the join row.
    seen.take();
    let tag = book
        .assoc(Book::tags)
        .create(Tag::new().set(Tag::name, "lang"))
        .on(db)
        .await?;
    assert_eq!(
        plain(seen.take()),
        [
            r#"INSERT INTO "w1f_tags" ("name") VALUES (?)"#,
            r#"INSERT INTO "w1f_taggings" ("book_id", "tag_id") VALUES (?, ?)"#,
        ]
    );
    let other = Tag::new().set(Tag::name, "fast").create().on(db).await?;
    book.assoc(Book::tags).push(&other).on(db).await?;
    assert_eq!(Tagging::query().count().on(db).await?, 2);
    // delete removes the join row only.
    assert_eq!(book.assoc(Book::tags).delete(&tag).on(db).await?, 1);
    assert_eq!(Tagging::query().count().on(db).await?, 1);
    assert_eq!(Tag::query().count().on(db).await?, 2);
    // replace links exactly the given tags.
    book.assoc(Book::tags)
        .replace(std::slice::from_ref(&tag))
        .on(db)
        .await?;
    let names: Vec<String> = book
        .related(Book::tags)
        .order(Tag::id)
        .all()
        .on(db)
        .await?
        .into_iter()
        .map(|t| t.name)
        .collect();
    assert_eq!(names, ["lang"]);
    assert_eq!(book.assoc(Book::tags).clear().on(db).await?, 1);
    assert_eq!(Tagging::query().count().on(db).await?, 0);
    guide_example(db).await
}

/// The guide's example (`docs/guide/querying.md` §48).
async fn guide_example(db: &Db) -> Result<()> {
    let author = Author::new()
        .set(Author::name, "Dee")
        .create()
        .on(db)
        .await?;
    let book = author
        .assoc(Author::books)
        .create(Book::new().set(Book::title, "Typed"))
        .on(db)
        .await?;
    let tag = book
        .assoc(Book::tags)
        .create(Tag::new().set(Tag::name, "new"))
        .on(db)
        .await?;
    assert_eq!(tag.name, "new");
    author.assoc(Author::books).clear().on(db).await?;
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("w1_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    for table in ["taggings", "tags", "profiles", "notes", "books", "authors"] {
        raw::execute(&format!("DROP TABLE w1f_{table}"))
            .run()
            .on(&db)
            .await?;
    }
    Ok(())
}
