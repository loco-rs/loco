//! Proof PD (PLAN §3): the create shape. `create` exists only once every required
//! column has a value; this file is the accept half, `tests/ui/p4_*.rs` and
//! `tests/ui/p6_*.rs` are the reject half.
//!
//! Primary design: `NewPost<State>` with one `Set`/`Unset` slot per required column.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::type_complexity
)]

use loco_orm::prelude::*;
use loco_orm::Writable;
use loco_orm::{raw, ConnectOptions, FixedClock};

#[db_enum(text)]
pub enum Status {
    Draft,
    InReview,
    Published,
}

#[model]
pub struct User {
    pub id: Id<User>,
    pub email: String,
}

#[model]
pub struct Post {
    pub id: Id<Post>,
    pub user_id: Id<User>,
    pub title: String,
    pub status: Status,
    pub body: Option<String>,
    #[column(default)]
    pub votes: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// A model without required columns: `create` is available at once.
#[model]
pub struct Counter {
    pub id: Id<Counter>,
    #[column(default)]
    pub hits: i64,
    pub note: Option<String>,
}

fn clock_time() -> Timestamp {
    match "2026-01-01T00:00:00Z".parse::<Timestamp>() {
        Ok(at) => at,
        Err(error) => panic!("bad timestamp literal: {error}"),
    }
}

async fn setup() -> Result<(Db, User)> {
    let options = ConnectOptions::new("sqlite::memory:").clock(FixedClock(clock_time()));
    let db = Db::connect_with(options).await?;
    // TODO(spec §10): replace with migrations once the schema builder exists.
    for ddl in [
        "CREATE TABLE users (id INTEGER PRIMARY KEY AUTOINCREMENT, email TEXT NOT NULL)",
        "CREATE TABLE posts (id INTEGER PRIMARY KEY AUTOINCREMENT, \
         user_id INTEGER NOT NULL REFERENCES users(id), title TEXT NOT NULL, \
         status TEXT NOT NULL, body TEXT, votes INTEGER NOT NULL DEFAULT 0, \
         created_at TEXT NOT NULL, updated_at TEXT NOT NULL)",
        "CREATE TABLE counters (id INTEGER PRIMARY KEY AUTOINCREMENT, \
         hits INTEGER NOT NULL DEFAULT 7, note TEXT)",
    ] {
        raw::execute(ddl).run().on(&db).await?;
    }
    let user = User::new()
        .set(User::email, "alice@x.test")
        .create()
        .on(&db)
        .await?;
    Ok((db, user))
}

#[tokio::test]
async fn required_columns_in_any_order() -> Result<()> {
    let (db, user) = setup().await?;

    let a = Post::new()
        .set(Post::user_id, user.id)
        .set(Post::title, "a")
        .set(Post::status, Status::Draft)
        .create()
        .on(&db)
        .await?;
    let b = Post::new()
        .set(Post::status, Status::Published)
        .set(Post::title, "b")
        .set(Post::user_id, user.id)
        .create()
        .on(&db)
        .await?;
    // Optional setters may come before, between or after the required ones.
    let c = Post::new()
        .set(Post::votes, 3)
        .set(Post::title, String::from("c"))
        .set(Post::body, "text")
        .set(Post::user_id, user.id)
        .set(Post::status, Status::InReview)
        .create()
        .on(&db)
        .await?;

    assert_eq!((a.title.as_str(), a.status), ("a", Status::Draft));
    assert_eq!((b.title.as_str(), b.status), ("b", Status::Published));
    assert_eq!(
        (c.title.as_str(), c.status, c.votes),
        ("c", Status::InReview, 3)
    );
    assert_ne!(a.id, b.id);

    // What came back is what the database stored.
    assert_eq!(Post::find(c.id).on(&db).await?, c);
    assert_eq!(
        Post::filter(Post::status.eq(Status::InReview))
            .count()
            .on(&db)
            .await?,
        1
    );
    Ok(())
}

#[tokio::test]
async fn nullable_columns_take_a_value_some_or_none() -> Result<()> {
    let (db, user) = setup().await?;
    let base = || {
        Post::new()
            .set(Post::user_id, user.id)
            .set(Post::title, "t")
            .set(Post::status, Status::Draft)
    };

    let omitted = base().create().on(&db).await?;
    let from_str = base().set(Post::body, "b").create().on(&db).await?;
    let from_string = base()
        .set(Post::body, String::from("b"))
        .create()
        .on(&db)
        .await?;
    let from_some = base()
        .set(Post::body, Some(String::from("b")))
        .create()
        .on(&db)
        .await?;
    let from_none = base().set(Post::body, None).create().on(&db).await?;
    let optional: Option<String> = None;
    let from_option = base().set(Post::body, optional).create().on(&db).await?;

    assert_eq!(omitted.body, None);
    assert_eq!(from_str.body.as_deref(), Some("b"));
    assert_eq!(from_string.body.as_deref(), Some("b"));
    assert_eq!(from_some.body.as_deref(), Some("b"));
    assert_eq!(from_none.body, None);
    assert_eq!(from_option.body, None);
    Ok(())
}

#[tokio::test]
async fn defaults_and_managed_timestamps() -> Result<()> {
    let (db, user) = setup().await?;

    // `votes` has a database default; the timestamps come from the clock.
    let post = Post::new()
        .set(Post::user_id, user.id)
        .set(Post::title, "t")
        .set(Post::status, Status::Draft)
        .create()
        .on(&db)
        .await?;
    assert_eq!(post.votes, 0);
    assert_eq!(post.created_at, clock_time());
    assert_eq!(post.updated_at, clock_time());

    // A managed column can still be given explicitly.
    let earlier = match "2025-06-01T12:00:00Z".parse::<Timestamp>() {
        Ok(at) => at,
        Err(error) => panic!("bad timestamp literal: {error}"),
    };
    let post = Post::new()
        .set(Post::user_id, user.id)
        .set(Post::title, "old")
        .set(Post::status, Status::Draft)
        .set(Post::created_at, earlier)
        .create()
        .on(&db)
        .await?;
    assert_eq!(post.created_at, earlier);
    assert_eq!(post.updated_at, clock_time());
    Ok(())
}

#[tokio::test]
async fn no_required_columns_and_an_explicit_key() -> Result<()> {
    let (db, _user) = setup().await?;

    let counter = Counter::new().create().on(&db).await?;
    assert_eq!(counter.hits, 7);
    assert_eq!(counter.note, None);

    let counter = Counter::new()
        .set(Counter::id, Id::new(100))
        .set(Counter::hits, 1)
        .set(Counter::note, "n")
        .create()
        .on(&db)
        .await?;
    assert_eq!(counter.id, Id::new(100));
    assert_eq!(counter.hits, 1);
    assert_eq!(Counter::find(100).on(&db).await?.note.as_deref(), Some("n"));
    Ok(())
}

#[tokio::test]
async fn the_shape_is_an_ordinary_value() -> Result<()> {
    let (db, user) = setup().await?;

    // `Writable::New` names the empty shape.
    let empty: <Post as Writable>::New = Post::new();
    let _ = empty;

    // Optional setters do not change the type, so a shape can be built in steps.
    let mut shape = Post::new()
        .set(Post::user_id, user.id)
        .set(Post::title, "steps")
        .set(Post::status, Status::Draft);
    for extra in [1, 2, 3] {
        shape = shape.set(Post::votes, extra);
    }
    let post = shape.create().on(&db).await?;
    assert_eq!(post.votes, 3);
    Ok(())
}
