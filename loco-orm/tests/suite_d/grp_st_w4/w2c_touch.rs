//! W2c: `#[belongs_to(.., touch)]`: the parent's `updated_at` moves when a child is
//! created, updated (and, when the key moved, the old parent too) or deleted. Behaviour
//! on SQLite always and on Postgres when `ORM_PG_URL` is set; the statement log of the
//! three writes on both.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::missing_const_for_fn
)]

use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};

use loco_orm::exec::Clock;
use loco_orm::prelude::*;
use loco_orm::{raw, ConnectOptions};

#[model(table_name = "w2c_posts")]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

// guide: touch
#[model(table_name = "w2c_comments")]
#[belongs_to(post: Post, touch)]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Id<Post>,
    pub body: String,
}

/// A clock that moves one second per reading.
#[derive(Clone, Default)]
struct Tick(Arc<AtomicI64>);

impl Clock for Tick {
    fn now(&self) -> Timestamp {
        Timestamp::from_timestamp(1_700_000_000 + self.0.fetch_add(1, Ordering::SeqCst), 0).unwrap()
    }
}

const SQLITE_DDL: [&str; 2] = [
    "CREATE TABLE w2c_posts (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL, \
     created_at TEXT NOT NULL, updated_at TEXT NOT NULL)",
    "CREATE TABLE w2c_comments (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     post_id INTEGER NOT NULL, body TEXT NOT NULL)",
];
const POSTGRES_DDL: [&str; 2] = [
    "CREATE TABLE w2c_posts (id bigserial PRIMARY KEY, title text NOT NULL, \
     created_at timestamptz NOT NULL, updated_at timestamptz NOT NULL)",
    "CREATE TABLE w2c_comments (id bigserial PRIMARY KEY, \
     post_id bigint NOT NULL, body text NOT NULL)",
];

async fn updated(db: &Db, id: Id<Post>) -> Result<Timestamp> {
    Ok(Post::find(id).on(db).await?.updated_at)
}

async fn checks(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let log: Arc<Mutex<Vec<String>>> = Arc::default();
    let sink = log.clone();
    db.on_statement(move |e| sink.lock().unwrap().push(e.sql().to_owned()));

    let first = Post::new().set(Post::title, "a").create().on(db).await?;
    let second = Post::new().set(Post::title, "b").create().on(db).await?;
    let (born, other) = (first.updated_at, second.updated_at);

    // Create: the parent moves, in one transaction with the insert.
    log.lock().unwrap().clear();
    let comment = Comment::new()
        .set(Comment::post_id, first.id)
        .set(Comment::body, "hi")
        .create()
        .on(db)
        .await?;
    let statements = log.lock().unwrap().clone();
    assert!(statements[0].starts_with("BEGIN"), "{statements:?}");
    assert!(
        statements[1].starts_with("INSERT INTO \"w2c_comments\""),
        "{statements:?}"
    );
    assert!(
        statements[2].starts_with("UPDATE \"w2c_posts\" SET \"updated_at\""),
        "{statements:?}"
    );
    assert!(statements[3].starts_with("COMMIT"), "{statements:?}");
    let after_create = updated(db, first.id).await?;
    assert!(after_create > born);
    assert_eq!(updated(db, second.id).await?, other);

    // Update: the parent moves; a changeset with no change sends nothing and touches nothing.
    let same = comment
        .clone()
        .change()
        .set(Comment::body, "hi")
        .update()
        .on(db)
        .await?;
    assert_eq!(updated(db, first.id).await?, after_create);
    let comment = same
        .change()
        .set(Comment::body, "ho")
        .update()
        .on(db)
        .await?;
    let after_update = updated(db, first.id).await?;
    assert!(after_update > after_create);

    // The key moves: both parents move.
    let comment = comment
        .change()
        .set(Comment::post_id, second.id)
        .update()
        .on(db)
        .await?;
    assert!(updated(db, first.id).await? > after_update);
    assert!(updated(db, second.id).await? > other);

    // Delete: the parent it pointed at moves.
    let before = updated(db, second.id).await?;
    comment.destroy().on(db).await?;
    assert!(updated(db, second.id).await? > before);

    Ok(())
}

#[tokio::test]
async fn touch_on_both_dialects() -> Result<()> {
    let db =
        Db::connect_with(ConnectOptions::new("sqlite::memory:").clock(Tick::default())).await?;
    checks(&db, &SQLITE_DDL).await?;
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("w2c_touch: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect_with(ConnectOptions::new(url).clock(Tick::default())).await?;
    checks(&db, &POSTGRES_DDL).await?;
    raw::execute("DROP TABLE w2c_comments")
        .run()
        .on(&db)
        .await?;
    raw::execute("DROP TABLE w2c_posts").run().on(&db).await?;
    Ok(())
}
