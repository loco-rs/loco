//! Unit AB (D200): deleting the join rows of a `has_many … through` moves the counter the join
//! model keeps (`#[polymorphic(.., counter_cache = col)]` or `belongs_to(.., counter_cache)`), and
//! `#[validate(numericality)]`. Statement snapshots for SQLite and Postgres; the behaviour runs
//! against SQLite always and Postgres when `ORM_PG_URL` is set. `docs/guide/querying.md` §102 is
//! `guide_through_counter_page`.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::type_complexity
)]

use std::sync::{Arc, Mutex};

use loco_orm::error::ErrorKind;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

#[model(table_name = "ab_posts")]
#[has_many(taggings: Tagging, as = taggable)]
#[has_many(tags: Tag, through = taggings, source = tag)]
pub struct Post {
    pub id: Id<Post>,
    #[column(default)]
    pub tags_count: Option<i32>,
}

#[model(table_name = "ab_tags")]
pub struct Tag {
    pub id: Id<Tag>,
    pub name: String,
}

/// `belongs_to :taggable, polymorphic: true, counter_cache: :tags_count`.
#[model(table_name = "ab_taggings")]
#[belongs_to(tag: Tag)]
pub struct Tagging {
    pub id: Id<Tagging>,
    pub tag_id: Option<Id<Tag>>,
    #[polymorphic(Post, counter_cache = tags_count)]
    pub taggable: TaggingTaggable,
}

/// `validates_numericality_of :pitch`.
#[model(table_name = "ab_pegs")]
pub struct TuningPeg {
    pub id: Id<TuningPeg>,
    #[validate(numericality)]
    pub pitch: Option<f64>,
}

const SQLITE_DDL: [&str; 4] = [
    "CREATE TABLE ab_posts (id INTEGER PRIMARY KEY AUTOINCREMENT, tags_count INTEGER DEFAULT 0)",
    "CREATE TABLE ab_tags (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE ab_taggings (id INTEGER PRIMARY KEY AUTOINCREMENT, tag_id INTEGER, taggable_type TEXT NOT NULL, taggable_id INTEGER NOT NULL)",
    "CREATE TABLE ab_pegs (id INTEGER PRIMARY KEY AUTOINCREMENT, pitch REAL)",
];

const POSTGRES_DDL: [&str; 8] = [
    "DROP TABLE IF EXISTS ab_taggings",
    "DROP TABLE IF EXISTS ab_posts",
    "DROP TABLE IF EXISTS ab_tags",
    "DROP TABLE IF EXISTS ab_pegs",
    "CREATE TABLE ab_posts (id bigserial PRIMARY KEY, tags_count integer DEFAULT 0)",
    "CREATE TABLE ab_tags (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE ab_taggings (id bigserial PRIMARY KEY, tag_id bigint, taggable_type text NOT NULL, taggable_id bigint NOT NULL)",
    "CREATE TABLE ab_pegs (id bigserial PRIMARY KEY, pitch double precision)",
];

/// The `DELETE` and `UPDATE` statements `body` sent.
async fn writes<F, Fut>(db: &Db, body: F) -> Vec<String>
where
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = Result<()>>,
{
    let log = Arc::new(Mutex::new(Vec::new()));
    let hook = Arc::clone(&log);
    let on = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let flag = Arc::clone(&on);
    db.on_statement(move |event| {
        let sql = event.sql();
        if flag.load(std::sync::atomic::Ordering::SeqCst)
            && (sql.starts_with("UPDATE") || sql.starts_with("DELETE"))
        {
            hook.lock().unwrap().push(sql.to_owned());
        }
    });
    body().await.unwrap();
    on.store(false, std::sync::atomic::Ordering::SeqCst);

    log.lock().unwrap().clone()
}

fn p(dialect: Dialect, n: usize) -> String {
    match dialect {
        Dialect::Sqlite => "?".to_owned(),
        _ => format!("${n}"),
    }
}

async fn guide_through_counter_page(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let dialect = db.dialect();
    let n = |i| p(dialect, i);
    let post = Post::new().create().on(db).await?;
    // `post.tags.create!(name: "doomed")`: the tagging counts the post.
    let tag = post
        .assoc(Post::tags)
        .create(Tag::new().set(Tag::name, "doomed"))
        .on(db)
        .await?;
    assert_eq!(Post::find(post.id).on(db).await?.tags_count, Some(1));
    // `post.tags.delete(tag)`: the join row goes and the counter moves down with it.
    let got = writes(db, || async {
        post.assoc(Post::tags).delete(&tag).on(db).await.map(|_| ())
    })
    .await;
    assert_eq!(got.len(), 2, "{got:?}");
    assert_eq!(
        got[0],
        format!(
            r#"DELETE FROM "ab_taggings" WHERE "ab_taggings"."id" = {}"#,
            n(1)
        )
    );
    assert_eq!(
        got[1],
        format!(
            r#"UPDATE "ab_posts" SET "tags_count" = COALESCE("ab_posts"."tags_count", {}) - {} WHERE "ab_posts"."id" = {}"#,
            n(1),
            n(2),
            n(3)
        )
    );
    assert_eq!(Post::find(post.id).on(db).await?.tags_count, Some(0));

    // `clear` and `replace` delete join rows the same way.
    let a = post
        .assoc(Post::tags)
        .create(Tag::new().set(Tag::name, "a"))
        .on(db)
        .await?;
    let b = post
        .assoc(Post::tags)
        .create(Tag::new().set(Tag::name, "b"))
        .on(db)
        .await?;
    assert_eq!(Post::find(post.id).on(db).await?.tags_count, Some(2));
    post.assoc(Post::tags)
        .replace(std::slice::from_ref(&a))
        .on(db)
        .await?;
    assert_eq!(Post::find(post.id).on(db).await?.tags_count, Some(1));
    post.assoc(Post::tags).replace(&[a, b]).on(db).await?;
    assert_eq!(Post::find(post.id).on(db).await?.tags_count, Some(2));
    post.assoc(Post::tags).clear().on(db).await?;
    assert_eq!(Post::find(post.id).on(db).await?.tags_count, Some(0));

    // `validates_numericality_of :pitch`: a missing number is `not_a_number`.
    let missing = TuningPeg::new().create().on(db).await.unwrap_err();
    assert_eq!(
        missing.to_string(),
        "Validation failed: Pitch is not a number"
    );
    let peg = TuningPeg::new()
        .set(TuningPeg::pitch, 440.0)
        .create()
        .on(db)
        .await?;
    assert_eq!(peg.pitch, Some(440.0));
    assert_eq!(ErrorKind::NotANumber { value: None }.code(), "not_a_number");
    assert_eq!(
        ErrorKind::NotANumber { value: None }.message(),
        "is not a number"
    );
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    guide_through_counter_page(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("ab_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    guide_through_counter_page(&db, &POSTGRES_DDL).await?;
    for statement in [
        "DROP TABLE ab_taggings",
        "DROP TABLE ab_posts",
        "DROP TABLE ab_tags",
        "DROP TABLE ab_pegs",
    ] {
        raw::execute(statement).run().on(&db).await?;
    }
    Ok(())
}
