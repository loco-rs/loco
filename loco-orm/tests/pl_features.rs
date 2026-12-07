//! `Preloader` (PL, D207): relations loaded for rows already in hand, target rows reused from
//! a pool (`available`), and rows of several models loaded together. Guide §109.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table = "pl_authors")]
#[has_many(posts: Post)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

#[model(table = "pl_posts")]
#[belongs_to(author: Author)]
#[has_many(comments: Comment)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Id<Author>,
    pub title: String,
}

#[model(table = "pl_books")]
#[belongs_to(author: Author)]
pub struct Book {
    pub id: Id<Book>,
    pub author_id: Id<Author>,
    pub title: String,
}

#[model(table = "pl_comments")]
#[belongs_to(post: Post)]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Id<Post>,
    pub body: String,
}

const SQLITE_DDL: [&str; 4] = [
    "CREATE TABLE pl_authors (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE pl_posts (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     author_id INTEGER NOT NULL REFERENCES pl_authors(id), title TEXT NOT NULL)",
    "CREATE TABLE pl_books (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     author_id INTEGER NOT NULL REFERENCES pl_authors(id), title TEXT NOT NULL)",
    "CREATE TABLE pl_comments (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     post_id INTEGER NOT NULL REFERENCES pl_posts(id), body TEXT NOT NULL)",
];

const POSTGRES_DDL: [&str; 8] = [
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
    let list = sql.split(" IN (").nth(1).unwrap_or_default();
    let list = list.split(')').next().unwrap_or_default();
    list.split(',').filter(|k| !k.trim().is_empty()).count()
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run(db).await?;
    }
    let ann = Author::new().name("Ann").create(db).await?;
    let bob = Author::new().name("Bob").create(db).await?;
    let cy = Author::new().name("Cy").create(db).await?;
    let p_ann = Post::new().author_id(ann.id).title("A1").create(db).await?;
    let p_bob = Post::new().author_id(bob.id).title("B1").create(db).await?;
    let p_cy = Post::new().author_id(cy.id).title("C1").create(db).await?;
    let b_ann = Book::new().author_id(ann.id).title("Book A").create(db).await?;
    let b_cy = Book::new().author_id(cy.id).title("Book C").create(db).await?;
    Comment::new().post_id(p_ann.id).body("c1").create(db).await?;
    let log = record(db);
    take(&log);

    // Rows in hand, one relation: one statement, the order given, no read of `pl_posts`.
    let held = vec![p_bob.clone(), p_ann.clone()];
    let loaded = Preloader::on(held).with(Post::author).run(db).await?;
    let sql = take(&log);
    assert_eq!(sql.len(), 1);
    assert!(sql[0].contains("pl_authors") && !sql[0].contains("FROM \"pl_posts\""));
    assert_eq!(loaded[0].author().name, "Bob");
    assert_eq!(loaded[1].author().name, "Ann");

    // No rows: no statement.
    let none = Preloader::on(Vec::<Post>::new()).with(Post::author).run(db).await?;
    assert!(none.is_empty());
    assert!(take(&log).is_empty());

    // A pool that covers every key: no statement, and the pool's rows are the targets (the
    // pool row is edited in memory, so a read from the table would show another name).
    let mut local = ann.clone();
    local.name = "Ann (held)".into();
    let covered = Preloader::on(vec![p_ann.clone()])
        .with(Post::author.available([local.clone()]))
        .run(db)
        .await?;
    assert!(take(&log).is_empty());
    assert_eq!(covered[0].author().name, "Ann (held)");

    // A pool that covers some keys: one statement for the others only.
    let mixed = Preloader::on(vec![p_ann.clone(), p_bob.clone(), p_cy.clone()])
        .with(Post::author.available([local.clone()]))
        .run(db)
        .await?;
    let sql = take(&log);
    assert_eq!(sql.len(), 1);
    assert_eq!(keys_in(&sql[0]), 2);
    assert_eq!(mixed[0].author().name, "Ann (held)");
    assert_eq!(mixed[1].author().name, "Bob");
    assert_eq!(mixed[2].author().name, "Cy");

    // A pool of other rows covers nothing: the statement is sent for the key.
    let other = Preloader::on(vec![p_ann.clone()])
        .with(Post::author.available([bob.clone()]))
        .run(db)
        .await?;
    assert_eq!(take(&log).len(), 1);
    assert_eq!(other[0].author().name, "Ann");

    // A scoped include reads: the pool is not used (Rails "queries when scoped").
    let scoped = Preloader::on(vec![p_ann.clone()])
        .with(Post::author.filter(Author::name.eq("Ann")).available([local.clone()]))
        .run(db)
        .await?;
    assert_eq!(take(&log).len(), 1);
    assert_eq!(scoped[0].author().name, "Ann");

    // A has_many reads: it has no pool (`available` does not compile on it: see the ui probe).
    let with_comments = Preloader::on(vec![p_ann.clone()])
        .with(Post::comments)
        .run(db)
        .await?;
    assert_eq!(take(&log).len(), 1);
    assert_eq!(with_comments[0].comments().len(), 1);

    // Rows of two models, the same target and key: one statement for both.
    let (books, posts) = Preloader::on(vec![b_ann.clone(), b_cy.clone()])
        .with(Book::author)
        .also(Preloader::on(vec![p_ann.clone(), p_bob.clone()]).with(Post::author))
        .run(db)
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
        .with(Post::author)
        .also(Preloader::on(vec![Comment::query().first(db).await?.unwrap()]).with(Comment::post))
        .run(db)
        .await?;
    assert_eq!(take(&log).len(), 3);
    assert_eq!(posts[0].author().name, "Ann");
    assert_eq!(comments[0].post().title, "A1");

    // A pool inside a group still lets the group read what the pool lacks.
    let (books, posts) = Preloader::on(vec![b_ann.clone()])
        .with(Book::author.available([local.clone()]))
        .also(Preloader::on(vec![p_bob.clone()]).with(Post::author))
        .run(db)
        .await?;
    let sql = take(&log);
    assert_eq!(sql.len(), 1);
    assert_eq!(keys_in(&sql[0]), 1);
    assert_eq!(books[0].author().name, "Ann (held)");
    assert_eq!(posts[0].author().name, "Bob");
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = std::env::var("ORM_PG_URL") else {
        eprintln!("pl_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    for statement in [
        "DROP TABLE pl_comments",
        "DROP TABLE pl_books",
        "DROP TABLE pl_posts",
        "DROP TABLE pl_authors",
    ] {
        raw::execute(statement).run(&db).await?;
    }
    Ok(())
}
