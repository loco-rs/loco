//! A touch reaches the rows the relation reads, as Rails' touch of `record.public_send(name)` does:
//! a parent hidden by its default scope or by the relation's own scope keeps its `updated_at`,
//! and so does an owned row outside the scope of a `has_one(.., touch)`.

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "ts_authors")]
pub struct Author {
    pub id: Id<Author>,
    pub active: bool,
}

#[model(table_name = "ts_posts", default_scope = |q| q.filter(Post::hidden.eq(false)))]
#[has_one(summary: Summary, foreign_key = post_id, scope = |q| q.filter(Summary::live.eq(true)), touch)]
pub struct Post {
    pub id: Id<Post>,
    pub hidden: bool,
    pub updated_at: Timestamp,
}

/// The rows of `ts_posts` whatever their scope.
#[model(table_name = "ts_posts")]
pub struct AnyPost {
    pub id: Id<AnyPost>,
    pub updated_at: Timestamp,
}

#[model(table_name = "ts_summaries")]
pub struct Summary {
    pub id: Id<Summary>,
    pub post_id: i64,
    pub live: bool,
    pub updated_at: Timestamp,
}

#[model(table_name = "ts_comments")]
#[belongs_to(post: Post, touch)]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Id<Post>,
    pub body: String,
}

/// A default scope that joins.
#[model(table_name = "ts_books", default_scope = |q| q.joins(Book::author).filter(Author::active.eq(true)))]
#[belongs_to(author: Author)]
pub struct Book {
    pub id: Id<Book>,
    pub author_id: Id<Author>,
    pub updated_at: Timestamp,
}

#[model(table_name = "ts_books")]
pub struct AnyBook {
    pub id: Id<AnyBook>,
    pub author_id: i64,
    pub updated_at: Timestamp,
}

#[model(table_name = "ts_reviews")]
#[belongs_to(book: Book, touch)]
#[belongs_to(own: AnyBook, foreign_key = own_id, scope = |q| q.filter(AnyBook::author_id.eq(1)), touch)]
pub struct Review {
    pub id: Id<Review>,
    pub book_id: Option<Id<Book>>,
    pub own_id: Option<Id<AnyBook>>,
}

const OLD: &str = "2000-01-01 00:00:00";

async fn setup(db: &Db, id: &str, time: &str) -> Result<()> {
    let old = format!("'{OLD}'");
    for statement in [
        format!("CREATE TABLE ts_authors (id {id}, active boolean NOT NULL)"),
        format!("CREATE TABLE ts_posts (id {id}, hidden boolean NOT NULL, updated_at {time} NOT NULL)"),
        format!("CREATE TABLE ts_summaries (id {id}, post_id bigint NOT NULL, live boolean NOT NULL, updated_at {time} NOT NULL)"),
        format!("CREATE TABLE ts_comments (id {id}, post_id bigint NOT NULL, body text NOT NULL)"),
        format!("CREATE TABLE ts_books (id {id}, author_id bigint NOT NULL, updated_at {time} NOT NULL)"),
        format!("CREATE TABLE ts_reviews (id {id}, book_id bigint, own_id bigint)"),
        "INSERT INTO ts_authors (id, active) VALUES (1, true), (2, false)".to_owned(),
        format!("INSERT INTO ts_posts (id, hidden, updated_at) VALUES (1, false, {old}), (2, true, {old}), (3, true, {old})"),
        format!("INSERT INTO ts_summaries (id, post_id, live, updated_at) VALUES (1, 1, false, {old}), (2, 1, true, {old})"),
        format!("INSERT INTO ts_books (id, author_id, updated_at) VALUES (1, 1, {old}), (2, 2, {old}), (3, 1, {old}), (4, 2, {old})"),
    ] {
        raw::execute(&statement).run().on(db).await?;
    }
    Ok(())
}

fn is_old(at: Timestamp) -> bool {
    at.timestamp() < 1_000_000_000
}

async fn checks(db: &Db) -> Result<()> {
    let old_post =
        |id: i64| async move { Ok::<_, Error>(is_old(AnyPost::find(id).on(db).await?.updated_at)) };
    let old_book =
        |id: i64| async move { Ok::<_, Error>(is_old(AnyBook::find(id).on(db).await?.updated_at)) };

    // A parent its default scope hides: `comment.post` is nil, nothing is touched.
    let comment = Comment::new()
        .set(Comment::post_id, Id::new(2))
        .set(Comment::body, "a")
        .create()
        .on(db)
        .await?;
    assert!(
        old_post(2).await?,
        "the hidden post was touched by a create"
    );
    // The key moves from a hidden parent to one that is seen: only the second is touched.
    let comment = comment
        .change()
        .set(Comment::post_id, Id::new(1))
        .update()
        .on(db)
        .await?;
    assert!(old_post(2).await?, "the hidden post was touched by a move");
    assert!(!old_post(1).await?, "the post in the scope is touched");
    // The same inside a transaction, where the touch waits for the end.
    db.transaction(async |tx| {
        comment
            .change()
            .set(Comment::post_id, Id::new(3))
            .update()
            .on(tx)
            .await
    })
    .await?;
    assert!(
        old_post(3).await?,
        "the hidden post was touched at the commit"
    );

    // A default scope that joins.
    for book in [1, 2] {
        Review::new()
            .set(Review::book_id, Some(Id::new(book)))
            .create()
            .on(db)
            .await?;
    }
    assert!(
        !old_book(1).await?,
        "the book of an active author is touched"
    );
    assert!(
        old_book(2).await?,
        "the book of an inactive author was touched"
    );

    // The relation's own scope.
    for book in [3, 4] {
        Review::new()
            .set(Review::own_id, Some(Id::new(book)))
            .create()
            .on(db)
            .await?;
    }
    assert!(
        !old_book(3).await?,
        "the book in the relation's scope is touched"
    );
    assert!(
        old_book(4).await?,
        "the book outside the relation's scope was touched"
    );

    // `has_one(.., touch)` with a scope: the row it reads, not the other one of this owner.
    Post::find(1).on(db).await?.touch().on(db).await?;
    assert!(
        is_old(Summary::find(1).on(db).await?.updated_at),
        "the summary outside the scope was touched"
    );
    assert!(
        !is_old(Summary::find(2).on(db).await?.updated_at),
        "the live summary is touched"
    );
    Ok(())
}

#[tokio::test]
async fn touch_reaches_the_rows_the_relation_reads() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    setup(&db, "INTEGER PRIMARY KEY AUTOINCREMENT", "TEXT").await?;
    checks(&db).await?;
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("touch_scopes: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    for table in [
        "authors",
        "posts",
        "summaries",
        "comments",
        "books",
        "reviews",
    ] {
        raw::execute(&format!("DROP TABLE IF EXISTS ts_{table}"))
            .run()
            .on(&db)
            .await?;
    }
    setup(&db, "bigserial PRIMARY KEY", "timestamptz").await?;
    checks(&db).await
}
