//! Unit AB (D200): `counter_cache = column` on `#[morph_to]`. A polymorphic reference counts
//! itself on the target row it names: created, moved to another target or class, deleted.
//! Statement snapshots for SQLite and Postgres; the behaviour runs against SQLite always and
//! Postgres when `ORM_PG_URL` is set. `docs/guide/querying.md` §102 is `guide_morph_counter_page`.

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

#[model(table = "ab_posts")]
pub struct Post {
    pub id: Id<Post>,
    #[column(default)]
    pub tags_count: Option<i32>,
}

#[model(table = "ab_comments")]
pub struct Comment {
    pub id: Id<Comment>,
    #[column(default)]
    pub tags_count: Option<i32>,
}

/// `belongs_to :taggable, polymorphic: true, counter_cache: :tags_count`.
#[model(table = "ab_taggings")]
pub struct Tagging {
    pub id: Id<Tagging>,
    #[morph_to(Post, Comment, counter_cache = tags_count)]
    pub taggable: TaggingTaggable,
}

const SQLITE_DDL: [&str; 3] = [
    "CREATE TABLE ab_posts (id INTEGER PRIMARY KEY AUTOINCREMENT, tags_count INTEGER DEFAULT 0)",
    "CREATE TABLE ab_comments (id INTEGER PRIMARY KEY AUTOINCREMENT, tags_count INTEGER DEFAULT 0)",
    "CREATE TABLE ab_taggings (id INTEGER PRIMARY KEY AUTOINCREMENT, taggable_type TEXT NOT NULL, taggable_id INTEGER NOT NULL)",
];

const POSTGRES_DDL: [&str; 6] = [
    "DROP TABLE IF EXISTS ab_taggings",
    "DROP TABLE IF EXISTS ab_posts",
    "DROP TABLE IF EXISTS ab_comments",
    "CREATE TABLE ab_posts (id bigserial PRIMARY KEY, tags_count integer DEFAULT 0)",
    "CREATE TABLE ab_comments (id bigserial PRIMARY KEY, tags_count integer DEFAULT 0)",
    "CREATE TABLE ab_taggings (id bigserial PRIMARY KEY, taggable_type text NOT NULL, taggable_id bigint NOT NULL)",
];

/// The `UPDATE` statements `body` sent.
async fn updates<F, Fut>(db: &Db, body: F) -> Vec<String>
where
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = Result<()>>,
{
    let log = Arc::new(Mutex::new(Vec::new()));
    let hook = Arc::clone(&log);
    let on = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let flag = Arc::clone(&on);
    db.on_statement(move |event| {
        if flag.load(std::sync::atomic::Ordering::SeqCst) && event.sql().starts_with("UPDATE") {
            hook.lock().unwrap().push(event.sql().to_owned());
        }
    });
    body().await.unwrap();
    on.store(false, std::sync::atomic::Ordering::SeqCst);
    let out = log.lock().unwrap().clone();
    out
}

#[track_caller]
fn snap(name: &str, got: &[String], want: &[String]) {
    assert!(got == want, "{name}\n  got:  {got:#?}\n  want: {want:#?}");
}

fn p(dialect: Dialect, n: usize) -> String {
    match dialect {
        Dialect::Sqlite => "?".to_owned(),
        _ => format!("${n}"),
    }
}

async fn counts(
    db: &Db,
    post: Id<Post>,
    comment: Id<Comment>,
) -> Result<(Option<i32>, Option<i32>)> {
    Ok((
        Post::find(post, db).await?.tags_count,
        Comment::find(comment, db).await?.tags_count,
    ))
}

async fn guide_morph_counter_page(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run(db).await?;
    }
    let dialect = db.dialect();
    let n = |i| p(dialect, i);
    let post = Post::new().create(db).await?;
    let comment = Comment::new().create(db).await?;
    assert_eq!(counts(db, post.id, comment.id).await?, (Some(0), Some(0)));

    // Creating a tagging counts the target it names, and only that one.
    let mut tagging = None;
    let got = updates(db, || async {
        tagging = Some(Tagging::new().taggable(post.id).create(db).await?);
        Ok(())
    })
    .await;
    snap(
        "create",
        &got,
        &[format!(
            r#"UPDATE "ab_posts" SET "tags_count" = COALESCE("ab_posts"."tags_count", {}) + {} WHERE "ab_posts"."id" = {}"#,
            n(1),
            n(2),
            n(3)
        )],
    );
    let tagging = tagging.unwrap();
    assert_eq!(counts(db, post.id, comment.id).await?, (Some(1), Some(0)));

    // `tagging.taggable = comment`: the old target counts one fewer, the new one more.
    let mut moved = None;
    let got = updates(db, || async {
        moved = Some(
            tagging
                .clone()
                .change()
                .taggable(TaggingTaggable::Comment(comment.id))
                .update(db)
                .await?,
        );
        Ok(())
    })
    .await;
    let moved = moved.unwrap();
    assert_eq!(got.len(), 3, "{got:?}");
    assert!(got[0].starts_with(r#"UPDATE "ab_taggings""#), "{got:?}");
    assert!(got[1].starts_with(r#"UPDATE "ab_posts""#), "{got:?}");
    assert!(got[2].starts_with(r#"UPDATE "ab_comments""#), "{got:?}");
    assert_eq!(counts(db, post.id, comment.id).await?, (Some(0), Some(1)));

    // A write that leaves the reference where it is counts nothing.
    let got = updates(db, || async {
        moved
            .clone()
            .change()
            .taggable(TaggingTaggable::Comment(comment.id))
            .update(db)
            .await
            .map(|_| ())
    })
    .await;
    assert!(got.iter().all(|s| !s.contains("tags_count")), "{got:?}");
    assert_eq!(counts(db, post.id, comment.id).await?, (Some(0), Some(1)));

    // Deleting the tagging counts its target down.
    moved.delete(db).await?;
    assert_eq!(counts(db, post.id, comment.id).await?, (Some(0), Some(0)));
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    guide_morph_counter_page(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = std::env::var("ORM_PG_URL") else {
        eprintln!("ab_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    guide_morph_counter_page(&db, &POSTGRES_DDL).await?;
    for statement in [
        "DROP TABLE ab_taggings",
        "DROP TABLE ab_posts",
        "DROP TABLE ab_comments",
    ] {
        raw::execute(statement).run(&db).await?;
    }
    Ok(())
}
