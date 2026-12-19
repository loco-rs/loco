//! `Preloader` (PL, D207): relations loaded for rows already in hand, target rows reused from
//! a pool (`available`), and rows of several models loaded together. Guide §109.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "pl_authors")]
#[has_many(posts: Post)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

#[model(table_name = "pl_posts")]
#[belongs_to(author: Author)]
#[has_many(comments: Comment)]
#[has_many(pins: Pin, as = target, dependent = nullify)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Id<Author>,
    pub title: String,
}

#[model(table_name = "pl_books")]
#[belongs_to(author: Author)]
pub struct Book {
    pub id: Id<Book>,
    pub author_id: Id<Author>,
    pub title: String,
}

/// A pin points at a post, a book, or nothing: `belongs_to :target, polymorphic: true,
/// optional: true`.
#[model(table_name = "pl_pins")]
pub struct Pin {
    pub id: Id<Pin>,
    #[polymorphic(Post, Book)]
    pub target: Option<Subject>,
    pub note: String,
}

#[model(table_name = "pl_comments")]
#[belongs_to(post: Post)]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Id<Post>,
    pub body: String,
}

const SQLITE_DDL: [&str; 5] = [
    "CREATE TABLE pl_authors (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE pl_posts (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     author_id INTEGER NOT NULL REFERENCES pl_authors(id), title TEXT NOT NULL)",
    "CREATE TABLE pl_books (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     author_id INTEGER NOT NULL REFERENCES pl_authors(id), title TEXT NOT NULL)",
    "CREATE TABLE pl_comments (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     post_id INTEGER NOT NULL REFERENCES pl_posts(id), body TEXT NOT NULL)",
    "CREATE TABLE pl_pins (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     target_type TEXT, target_id INTEGER, note TEXT NOT NULL)",
];

const POSTGRES_DDL: [&str; 10] = [
    "DROP TABLE IF EXISTS pl_pins",
    "DROP TABLE IF EXISTS pl_comments",
    "DROP TABLE IF EXISTS pl_books",
    "DROP TABLE IF EXISTS pl_posts",
    "DROP TABLE IF EXISTS pl_authors",
    "CREATE TABLE pl_authors (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE pl_posts (id bigserial PRIMARY KEY, \
     author_id bigint NOT NULL REFERENCES pl_authors(id), title text NOT NULL)",
    "CREATE TABLE pl_books (id bigserial PRIMARY KEY, \
     author_id bigint NOT NULL REFERENCES pl_authors(id), title text NOT NULL)",
    "CREATE TABLE pl_comments (id bigserial PRIMARY KEY, \
     post_id bigint NOT NULL REFERENCES pl_posts(id), body text NOT NULL)",
    "CREATE TABLE pl_pins (id bigserial PRIMARY KEY, \
     target_type text, target_id bigint, note text NOT NULL)",
];

type Log = Arc<Mutex<Vec<String>>>;

fn record(db: &Db) -> Log {
    let log: Log = Arc::default();
    let sink = log.clone();
    db.on_statement(move |e| {
        if !e.is_transaction_control() {
            sink.lock().unwrap().push(e.sql().to_owned());
        }
    });
    log
}

fn take(log: &Log) -> Vec<String> {
    std::mem::take(&mut *log.lock().unwrap())
}

/// The number of bound keys in the `IN (..)` list of a statement: `?` or `$n`.
fn keys_in(sql: &str) -> usize {
    // One owner reads `= ?` (D542), several read `IN (..)`.
    if !sql.contains(" IN (") {
        return usize::from(
            sql.contains(".\"id\" = ") || sql.contains(" = ?") || sql.contains(" = $1"),
        );
    }
    let list = sql.split(" IN (").nth(1).unwrap_or_default();
    let list = list.split(')').next().unwrap_or_default();
    list.split(',').filter(|k| !k.trim().is_empty()).count()
}

/// The column and message of the decode error reading the pin with this note.
async fn decode_failure(db: &Db, note: &str) -> (String, String) {
    match Pin::filter(Pin::note.eq(note)).first().on(db).await {
        Err(Error::Decode {
            column, message, ..
        }) => (column, message),
        other => panic!("expected a decode error, got {other:?}"),
    }
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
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
    let cy = Author::new()
        .set(Author::name, "Cy")
        .create()
        .on(db)
        .await?;
    let p_ann = Post::new()
        .set(Post::author_id, ann.id)
        .set(Post::title, "A1")
        .create()
        .on(db)
        .await?;
    let p_bob = Post::new()
        .set(Post::author_id, bob.id)
        .set(Post::title, "B1")
        .create()
        .on(db)
        .await?;
    let p_cy = Post::new()
        .set(Post::author_id, cy.id)
        .set(Post::title, "C1")
        .create()
        .on(db)
        .await?;
    let b_ann = Book::new()
        .set(Book::author_id, ann.id)
        .set(Book::title, "Book A")
        .create()
        .on(db)
        .await?;
    let b_cy = Book::new()
        .set(Book::author_id, cy.id)
        .set(Book::title, "Book C")
        .create()
        .on(db)
        .await?;
    Comment::new()
        .set(Comment::post_id, p_ann.id)
        .set(Comment::body, "c1")
        .create()
        .on(db)
        .await?;
    let log = record(db);
    take(&log);

    // Rows in hand, one relation: one statement, the order given, no read of `pl_posts`.
    let held = vec![p_bob.clone(), p_ann.clone()];
    let loaded = Preloader::on(held)
        .includes(Post::author)
        .run()
        .on(db)
        .await?;
    let sql = take(&log);
    assert_eq!(sql.len(), 1);
    assert!(sql[0].contains("pl_authors") && !sql[0].contains("FROM \"pl_posts\""));
    assert_eq!(loaded[0].author().name, "Bob");
    assert_eq!(loaded[1].author().name, "Ann");

    // No rows: no statement.
    let none = Preloader::on(Vec::<Post>::new())
        .includes(Post::author)
        .run()
        .on(db)
        .await?;
    assert!(none.is_empty());
    assert!(take(&log).is_empty());

    // A pool that covers every key: no statement, and the pool's rows are the targets (the
    // pool row is edited in memory, so a read from the table would show another name).
    let mut local = ann.clone();
    local.name = "Ann (held)".into();
    let covered = Preloader::on(vec![p_ann.clone()])
        .includes(Post::author.available([local.clone()]))
        .run()
        .on(db)
        .await?;
    assert!(take(&log).is_empty());
    assert_eq!(covered[0].author().name, "Ann (held)");

    // A pool that covers some keys: one statement for the others only.
    let mixed = Preloader::on(vec![p_ann.clone(), p_bob.clone(), p_cy.clone()])
        .includes(Post::author.available([local.clone()]))
        .run()
        .on(db)
        .await?;
    let sql = take(&log);
    assert_eq!(sql.len(), 1);
    assert_eq!(keys_in(&sql[0]), 2);
    assert_eq!(mixed[0].author().name, "Ann (held)");
    assert_eq!(mixed[1].author().name, "Bob");
    assert_eq!(mixed[2].author().name, "Cy");

    // A pool of other rows covers nothing: the statement is sent for the key.
    let other = Preloader::on(vec![p_ann.clone()])
        .includes(Post::author.available([bob.clone()]))
        .run()
        .on(db)
        .await?;
    assert_eq!(take(&log).len(), 1);
    assert_eq!(other[0].author().name, "Ann");

    // A scoped include reads: the pool is not used (Rails "queries when scoped").
    let scoped = Preloader::on(vec![p_ann.clone()])
        .includes(
            Post::author
                .filter(Author::name.eq("Ann"))
                .available([local.clone()]),
        )
        .run()
        .on(db)
        .await?;
    assert_eq!(take(&log).len(), 1);
    assert_eq!(scoped[0].author().name, "Ann");

    // A has_many reads: it has no pool (`available` does not compile on it: see the ui probe).
    let with_comments = Preloader::on(vec![p_ann.clone()])
        .includes(Post::comments)
        .run()
        .on(db)
        .await?;
    assert_eq!(take(&log).len(), 1);
    assert_eq!(with_comments[0].comments().len(), 1);

    // Rows of two models, the same target and key: one statement for both.
    let (books, posts) = Preloader::on(vec![b_ann.clone(), b_cy.clone()])
        .includes(Book::author)
        .also(Preloader::on(vec![p_ann.clone(), p_bob.clone()]).includes(Post::author))
        .run()
        .on(db)
        .await?;
    let sql = take(&log);
    assert_eq!(sql.len(), 1);
    assert_eq!(keys_in(&sql[0]), 3);
    assert_eq!(books[0].author().name, "Ann");
    assert_eq!(books[1].author().name, "Cy");
    assert_eq!(posts[0].author().name, "Ann");
    assert_eq!(posts[1].author().name, "Bob");

    // Different relations of one model with different keys stay separate statements.
    let (posts, comments) = Preloader::on(vec![p_ann.clone()])
        .includes(Post::author)
        .also(
            Preloader::on(vec![Comment::query().first().on(db).await?.unwrap()])
                .includes(Comment::post),
        )
        .run()
        .on(db)
        .await?;
    assert_eq!(take(&log).len(), 3);
    assert_eq!(posts[0].author().name, "Ann");
    assert_eq!(comments[0].post().title, "A1");

    // A pool inside a group still lets the group read what the pool lacks.
    let (books, posts) = Preloader::on(vec![b_ann.clone()])
        .includes(Book::author.available([local.clone()]))
        .also(Preloader::on(vec![p_bob.clone()]).includes(Post::author))
        .run()
        .on(db)
        .await?;
    let sql = take(&log);
    assert_eq!(sql.len(), 1);
    assert_eq!(keys_in(&sql[0]), 1);
    assert_eq!(books[0].author().name, "Ann (held)");
    assert_eq!(posts[0].author().name, "Bob");

    // --- an optional `#[polymorphic]` -------------------------------------------------------
    // Created with no reference: both columns are NULL and the field reads `None`.
    let loose = Pin::new().set(Pin::note, "loose").create().on(db).await?;
    assert_eq!(loose.target, None);
    let columns = raw::query::<(Option<String>, Option<i64>)>(
        "SELECT target_type, target_id FROM pl_pins WHERE note = 'loose'",
    )
    .all()
    .on(db)
    .await?;
    assert_eq!(columns, [(None, None)]);
    // With a reference, as a model key, the key enum or `Some(..)`.
    let on_post = Pin::new()
        .set(Pin::note, "post")
        .set(Pin::target, p_ann.id)
        .create()
        .on(db)
        .await?;
    assert_eq!(on_post.target, Some(Subject::Post(p_ann.id)));
    let on_book = Pin::new()
        .set(Pin::note, "book")
        .set(Pin::target, Some(Subject::Book(b_ann.id)))
        .create()
        .on(db)
        .await?;
    assert_eq!(on_book.target, Some(Subject::Book(b_ann.id)));
    let cleared = Pin::new()
        .set(Pin::note, "cleared")
        .set(Pin::target, None)
        .create()
        .on(db)
        .await?;
    assert_eq!(cleared.target, None);

    // Clear and set again through a changeset.
    let moved = Pin::find(on_post.id)
        .on(db)
        .await?
        .change()
        .set(Pin::target, None)
        .update()
        .on(db)
        .await?;
    assert_eq!(moved.target, None);
    let back = moved
        .change()
        .set(Pin::target, p_bob.id)
        .update()
        .on(db)
        .await?;
    assert_eq!(back.target, Some(Subject::Post(p_bob.id)));
    assert_eq!(
        Pin::find(on_post.id).on(db).await?.target,
        Some(Subject::Post(p_bob.id))
    );

    // `where(target: nil)`: both columns are NULL.
    let none_ids = Pin::filter(Pin::target.none())
        .order(Pin::id.asc())
        .all()
        .on(db)
        .await?;
    let none_notes: Vec<&str> = none_ids.iter().map(|p| p.note.as_str()).collect();
    assert_eq!(none_notes, ["loose", "cleared"]);
    let some_ids = Pin::filter(Pin::target.some())
        .order(Pin::id.asc())
        .all()
        .on(db)
        .await?;
    let some_notes: Vec<&str> = some_ids.iter().map(|p| p.note.as_str()).collect();
    assert_eq!(some_notes, ["post", "book"]);
    // `where(target: [nil, a])`: the key column is NULL, or the kind and key of `a`.
    let either = Pin::filter(Pin::target.any_of([None, Some(Subject::Book(b_ann.id))]))
        .order(Pin::id.asc())
        .all()
        .on(db)
        .await?;
    let either_notes: Vec<&str> = either.iter().map(|p| p.note.as_str()).collect();
    assert_eq!(either_notes, ["loose", "book", "cleared"]);
    take(&log);

    // A preload: NULL is `None`, a stored reference its record, a dangling one `None`.
    raw::execute("UPDATE pl_pins SET target_id = 99999 WHERE note = 'book'")
        .run()
        .on(db)
        .await?;
    let pins = Pin::query()
        .includes(Pin::target)
        .order(Pin::id.asc())
        .all()
        .on(db)
        .await?;
    assert_eq!(
        pins.iter().map(|p| p.target().cloned()).collect::<Vec<_>>(),
        [None, Some(SubjectRecord::Post(p_bob.clone())), None, None]
    );

    // A reference with a kind and no key (or a key and no kind) is a half-set row: a decode
    // error, not a guess.
    raw::execute("INSERT INTO pl_pins (target_type, target_id, note) VALUES (NULL, 1, 'half')")
        .run()
        .on(db)
        .await?;
    assert_eq!(
        decode_failure(db, "half").await,
        (
            "target_id".to_owned(),
            "the key is set but the type is NULL".to_owned()
        )
    );
    // A kind with no key is half-set too.
    raw::execute(
        "INSERT INTO pl_pins (target_type, target_id, note) VALUES ('Post', NULL, 'half2')",
    )
    .run()
    .on(db)
    .await?;
    assert_eq!(
        decode_failure(db, "half2").await,
        (
            "target_id".to_owned(),
            "NULL in a column declared NOT NULL".to_owned()
        )
    );
    raw::execute("DELETE FROM pl_pins WHERE note IN ('half', 'half2')")
        .run()
        .on(db)
        .await?;

    // `dependent = nullify` on `has_many :pins, as: :target`: the pin stays, both columns NULL.
    Pin::new()
        .set(Pin::note, "again")
        .set(Pin::target, p_cy.id)
        .create()
        .on(db)
        .await?;
    p_cy.destroy().on(db).await?;
    let again = Pin::filter(Pin::note.eq("again"))
        .first()
        .on(db)
        .await?
        .unwrap();
    assert_eq!(again.target, None);
    guide_preloader_page(db).await?;
    guide_optional_morph_page(db).await
}

/// The guide's §109 preloader example.
async fn guide_preloader_page(db: &Db) -> Result<()> {
    let authors = Author::query().order(Author::id.asc()).all().on(db).await?;
    let posts = Post::query().order(Post::id.asc()).all().on(db).await?;
    let books = Book::query().order(Book::id.asc()).all().on(db).await?;
    let posts = Preloader::on(posts)
        .includes(Post::author.available(authors))
        .includes(Post::comments)
        .run()
        .on(db)
        .await?;
    assert_eq!(posts[0].author().name, "Ann");
    let (books, posts) = Preloader::on(books)
        .includes(Book::author)
        .also(
            Preloader::on(posts.into_iter().map(LoadedPost::into_model).collect())
                .includes(Post::author),
        )
        .run()
        .on(db)
        .await?;
    assert_eq!(books[0].author().name, "Ann");
    assert_eq!(posts.len(), 2);
    Ok(())
}

/// The guide's §109 optional polymorphic example.
async fn guide_optional_morph_page(db: &Db) -> Result<()> {
    let post = Post::query().first().on(db).await?.unwrap();
    Pin::new()
        .set(Pin::note, "loose guide")
        .create()
        .on(db)
        .await?;
    let pin = Pin::new()
        .set(Pin::note, "on a post guide")
        .set(Pin::target, post.id)
        .create()
        .on(db)
        .await?;
    let pin = pin.change().set(Pin::target, None).update().on(db).await?;
    assert_eq!(pin.target, None);
    let none = Pin::filter(Pin::target.none()).all().on(db).await?;
    assert!(none.iter().any(|p| p.note == "loose guide"));
    let loaded = Pin::query()
        .includes(Pin::target)
        .filter(Pin::note.eq("loose guide"))
        .first()
        .on(db)
        .await?
        .unwrap();
    assert_eq!(loaded.target().cloned(), None);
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
        eprintln!("pl_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    for statement in [
        "DROP TABLE pl_pins",
        "DROP TABLE pl_comments",
        "DROP TABLE pl_books",
        "DROP TABLE pl_posts",
        "DROP TABLE pl_authors",
    ] {
        raw::execute(statement).run().on(&db).await?;
    }
    Ok(())
}
