//! `through` writers over a composite hop, the two writers `ck_features.rs` leaves out (D1314):
//! `dependent = nullify` (every non-shared component of the link goes NULL, the owner's columns
//! stay) and `set` / `clear` of a singular `has_one … through` (the join row is re-pointed by all
//! the link's columns). SQLite always, Postgres when `ORM_PG_URL` is set. Guide §350.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

#[model(table_name = "ctm_posts", primary_key = (blog_id, id))]
#[has_many(post_tags: PostTag, foreign_key = (blog_id, post_id))]
#[has_many(tags: Tag, through = post_tags, source = tag, dependent = nullify)]
#[has_one(first_link: PostTag, foreign_key = (blog_id, post_id))]
#[has_one(main_tag: Tag, through = first_link, source = tag)]
pub struct Post {
    pub blog_id: i32,
    #[column(default)]
    pub id: i64,
    pub title: String,
}

/// The join row names the owner by `(blog_id, post_id)` and the tag by `(tag_shop, tag_code)`.
#[model(table_name = "ctm_post_tags")]
#[belongs_to(tag: Tag, foreign_key = (tag_shop, tag_code))]
pub struct PostTag {
    pub id: Id<PostTag>,
    pub blog_id: i32,
    pub post_id: i64,
    pub tag_shop: Option<i32>,
    pub tag_code: Option<i64>,
}

#[model(table_name = "ctm_tags", primary_key = (shop_id, code))]
pub struct Tag {
    pub shop_id: i32,
    pub code: i64,
    pub name: String,
}

const SQLITE_DDL: [&str; 3] = [
    "CREATE TABLE ctm_posts (blog_id INTEGER NOT NULL, id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL)",
    "CREATE TABLE ctm_post_tags (id INTEGER PRIMARY KEY AUTOINCREMENT, blog_id INTEGER NOT NULL, post_id INTEGER NOT NULL, tag_shop INTEGER, tag_code INTEGER)",
    "CREATE TABLE ctm_tags (shop_id INTEGER NOT NULL, code INTEGER NOT NULL, name TEXT NOT NULL, PRIMARY KEY (shop_id, code))",
];
const POSTGRES_DDL: [&str; 6] = [
    "DROP TABLE IF EXISTS ctm_posts",
    "DROP TABLE IF EXISTS ctm_post_tags",
    "DROP TABLE IF EXISTS ctm_tags",
    "CREATE TABLE ctm_posts (blog_id integer NOT NULL, id bigserial PRIMARY KEY, title text NOT NULL)",
    "CREATE TABLE ctm_post_tags (id bigserial PRIMARY KEY, blog_id integer NOT NULL, post_id bigint NOT NULL, tag_shop integer, tag_code bigint)",
    "CREATE TABLE ctm_tags (shop_id integer NOT NULL, code bigint NOT NULL, name text NOT NULL, PRIMARY KEY (shop_id, code))",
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

async fn links(db: &Db) -> Result<Vec<(i64, Option<i32>, Option<i64>)>> {
    let mut rows: Vec<_> = PostTag::query()
        .all()
        .on(db)
        .await?
        .into_iter()
        .map(|l| (l.post_id, l.tag_shop, l.tag_code))
        .collect();
    rows.sort_unstable();
    Ok(rows)
}

async fn run(db: &Db, ddl: &[&str], dialect: Dialect) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let ph = |n: usize| {
        if dialect == Dialect::Sqlite {
            "?".to_owned()
        } else {
            format!("${n}")
        }
    };
    let log = record(db);
    let post = Post::new()
        .set(Post::blog_id, 1)
        .set(Post::title, "p")
        .create()
        .on(db)
        .await?;
    let other = Post::new()
        .set(Post::blog_id, 1)
        .set(Post::title, "q")
        .create()
        .on(db)
        .await?;
    let a = Tag::new()
        .set(Tag::shop_id, 5)
        .set(Tag::code, 10)
        .set(Tag::name, "a")
        .create()
        .on(db)
        .await?;
    let b = Tag::new()
        .set(Tag::shop_id, 5)
        .set(Tag::code, 11)
        .set(Tag::name, "b")
        .create()
        .on(db)
        .await?;
    take(&log);

    // `dependent = nullify` over a composite link: every component of the tag link goes NULL
    // and the owner's own columns stay, so the row is still the post's.
    post.assoc(Post::tags).push(&a).on(db).await?;
    post.assoc(Post::tags).push(&b).on(db).await?;
    other.assoc(Post::tags).push(&a).on(db).await?;
    take(&log);
    assert_eq!(post.assoc(Post::tags).delete(&a).on(db).await?, 1);
    let sent = take(&log);
    assert_eq!(
        sent.last().unwrap(),
        &format!(
            r#"UPDATE "ctm_post_tags" SET "tag_shop" = {}, "tag_code" = {} WHERE "ctm_post_tags"."blog_id" = {} AND "ctm_post_tags"."post_id" = {} AND ("ctm_post_tags"."tag_shop" = {} AND "ctm_post_tags"."tag_code" = {})"#,
            ph(1),
            ph(2),
            ph(3),
            ph(4),
            ph(5),
            ph(6)
        )
    );
    // Rails' `delete_records(.., :nullify)` is one `update_all` by key: no read of the join rows.
    assert!(!sent.iter().any(|s| s.starts_with("SELECT")), "{sent:?}");
    assert_eq!(
        links(db).await?,
        [
            (post.id, None, None),
            (post.id, Some(5), Some(11)),
            (other.id, Some(5), Some(10))
        ]
    );
    // `clear` unlinks the rest of this post's tags the same way: Rails loads the collection (tag
    // `b`; the row nullified above links no tag) and writes the join rows of those targets.
    assert_eq!(post.assoc(Post::tags).clear().on(db).await?, 1);
    assert_eq!(
        links(db).await?,
        [
            (post.id, None, None),
            (post.id, None, None),
            (other.id, Some(5), Some(10))
        ]
    );
    raw::execute("DELETE FROM ctm_post_tags")
        .run()
        .on(db)
        .await?;

    // A singular through: `set` inserts the join row from both links, a second `set`
    // re-points the same row by every column of the tag link, `clear` destroys it.
    take(&log);
    let linked = post.assoc(Post::main_tag).set(&a).on(db).await?;
    assert_eq!((linked.tag_shop, linked.tag_code), (Some(5), Some(10)));
    let insert = take(&log)
        .into_iter()
        .find(|sql| sql.starts_with("INSERT"))
        .unwrap();
    assert!(
        insert.starts_with(&format!(
            r#"INSERT INTO "ctm_post_tags" ("blog_id", "post_id", "tag_shop", "tag_code") VALUES ({}, {}, {}, {}) RETURNING"#,
            ph(1),
            ph(2),
            ph(3),
            ph(4)
        )),
        "{insert}"
    );
    let moved = post.assoc(Post::main_tag).set(&b).on(db).await?;
    assert_eq!(moved.id, linked.id);
    assert_eq!((moved.tag_shop, moved.tag_code), (Some(5), Some(11)));
    assert_eq!(links(db).await?, [(post.id, Some(5), Some(11))]);
    assert_eq!(
        post.related(Post::main_tag)
            .first()
            .on(db)
            .await?
            .map(|t| t.name),
        Some("b".to_owned())
    );
    assert!(post.assoc(Post::main_tag).clear().on(db).await?);
    assert!(links(db).await?.is_empty());
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    run(&db, &SQLITE_DDL, Dialect::Sqlite).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("ck_through_more: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    run(&db, &POSTGRES_DDL, Dialect::Postgres).await?;
    for table in ["ctm_posts", "ctm_post_tags", "ctm_tags"] {
        raw::execute(&format!("DROP TABLE {table}"))
            .run()
            .on(&db)
            .await?;
    }
    Ok(())
}
