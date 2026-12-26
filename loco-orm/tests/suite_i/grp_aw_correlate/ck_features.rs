//! Composite keys end to end: a key order that differs from the struct's field
//! order, and `through` writers over composite hops (`push`, `create`, `replace`, `clear`,
//! `delete`). SQLite always, Postgres when `ORM_PG_URL` is set. `docs/guide/querying.md` §133 is
//! `guide_composite_through`.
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

/// The struct lists `id` first, the key is `(shop_id, id)` (Rails `Cart.primary_key = [:shop_id, :id]`).
#[model(table_name = "ck_carts", primary_key = (shop_id, id))]
pub struct Cart {
    pub id: i64,
    pub shop_id: i64,
    pub title: Option<String>,
}

/// `Sharded::BlogPost`: keyed by `(blog_id, id)`, tags through a sharded join table.
#[model(table_name = "ck_posts", primary_key = (blog_id, id))]
#[has_many(post_tags: PostTag, foreign_key = (blog_id, post_id))]
#[has_many(tags: Tag, through = post_tags, source = tag)]
pub struct Post {
    pub blog_id: i32,
    #[column(default)]
    pub id: i64,
    pub title: String,
}

#[model(table_name = "ck_post_tags", primary_key = (blog_id, id))]
#[belongs_to(post: Post, foreign_key = (blog_id, post_id))]
#[belongs_to(tag: Tag, foreign_key = (blog_id, tag_id))]
pub struct PostTag {
    pub blog_id: i32,
    #[column(default)]
    pub id: i64,
    pub post_id: Option<i64>,
    pub tag_id: Option<i64>,
}

#[model(table_name = "ck_tags", primary_key = (blog_id, id))]
#[has_many(post_tags: PostTag, foreign_key = (blog_id, tag_id))]
#[has_many(posts: Post, through = post_tags, source = post)]
pub struct Tag {
    pub blog_id: i32,
    #[column(default)]
    pub id: i64,
    pub name: String,
}

const SQLITE_DDL: [&str; 4] = [
    "CREATE TABLE ck_carts (id INTEGER NOT NULL, shop_id INTEGER NOT NULL, title TEXT, PRIMARY KEY (shop_id, id))",
    "CREATE TABLE ck_posts (blog_id INTEGER NOT NULL, id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL)",
    "CREATE TABLE ck_post_tags (blog_id INTEGER NOT NULL, id INTEGER PRIMARY KEY AUTOINCREMENT, post_id INTEGER, tag_id INTEGER CHECK (tag_id IS NULL OR tag_id <> 999))",
    "CREATE TABLE ck_tags (blog_id INTEGER NOT NULL, id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
];
const POSTGRES_DDL: [&str; 8] = [
    "DROP TABLE IF EXISTS ck_carts",
    "DROP TABLE IF EXISTS ck_posts",
    "DROP TABLE IF EXISTS ck_post_tags",
    "DROP TABLE IF EXISTS ck_tags",
    "CREATE TABLE ck_carts (id bigint NOT NULL, shop_id bigint NOT NULL, title text, PRIMARY KEY (shop_id, id))",
    "CREATE TABLE ck_posts (blog_id integer NOT NULL, id bigserial PRIMARY KEY, title text NOT NULL)",
    "CREATE TABLE ck_post_tags (blog_id integer NOT NULL, id bigserial PRIMARY KEY, post_id bigint, tag_id bigint CHECK (tag_id IS NULL OR tag_id <> 999))",
    "CREATE TABLE ck_tags (blog_id integer NOT NULL, id bigserial PRIMARY KEY, name text NOT NULL)",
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

async fn guide_composite_through(db: &Db, ddl: &[&str], dialect: Dialect) -> Result<()> {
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

    // A key order that is not the struct's field order: `first` and `find` use `(shop_id, id)`.
    Cart::insert_all([
        Cart::new()
            .set(Cart::id, 1)
            .set(Cart::shop_id, 2)
            .set(Cart::title, "b"),
        Cart::new()
            .set(Cart::id, 2)
            .set(Cart::shop_id, 1)
            .set(Cart::title, "a"),
        Cart::new()
            .set(Cart::id, 1)
            .set(Cart::shop_id, 1)
            .set(Cart::title, "c"),
    ])
    .run()
    .on(db)
    .await?;
    take(&log);
    let first = Cart::query().first().on(db).await?.unwrap();
    assert_eq!((first.shop_id, first.id), (1, 1));
    assert_eq!(
        take(&log),
        [format!(
            r#"SELECT "ck_carts"."id", "ck_carts"."shop_id", "ck_carts"."title" FROM "ck_carts" ORDER BY "ck_carts"."shop_id" ASC, "ck_carts"."id" ASC LIMIT {}"#,
            ph(1)
        )]
    );
    let found = Cart::find((2, 1)).on(db).await?;
    assert_eq!(found.title.as_deref(), Some("b"));
    assert_eq!(
        take(&log),
        [format!(
            r#"SELECT "ck_carts"."id", "ck_carts"."shop_id", "ck_carts"."title" FROM "ck_carts" WHERE "ck_carts"."shop_id" = {} AND "ck_carts"."id" = {} LIMIT {}"#,
            ph(1),
            ph(2),
            ph(3)
        )]
    );

    // `through` writers over composite hops.
    let post = Post::new()
        .set(Post::blog_id, 7)
        .set(Post::title, "p")
        .create()
        .on(db)
        .await?;
    let other = Post::new()
        .set(Post::blog_id, 8)
        .set(Post::title, "q")
        .create()
        .on(db)
        .await?;
    let rails = Tag::new()
        .set(Tag::blog_id, 7)
        .set(Tag::name, "rails")
        .create()
        .on(db)
        .await?;
    let rust = Tag::new()
        .set(Tag::blog_id, 7)
        .set(Tag::name, "rust")
        .create()
        .on(db)
        .await?;
    let foreign = Tag::new()
        .set(Tag::blog_id, 8)
        .set(Tag::name, "foreign")
        .create()
        .on(db)
        .await?;
    take(&log);

    post.assoc(Post::tags).push(&rails).on(db).await?;
    assert_eq!(
        take(&log),
        [format!(
            r#"INSERT INTO "ck_post_tags" ("blog_id", "post_id", "tag_id") VALUES ({}, {}, {}) RETURNING "blog_id", "id", "post_id", "tag_id""#,
            ph(1),
            ph(2),
            ph(3)
        )]
    );
    assert!(post.assoc(Post::tags).contains(&rails).on(db).await?);
    assert!(!post.assoc(Post::tags).contains(&rust).on(db).await?);
    assert!(!other.assoc(Post::tags).contains(&rails).on(db).await?);
    take(&log);

    let created = post
        .assoc(Post::tags)
        .create(Tag::new().set(Tag::blog_id, 7).set(Tag::name, "new"))
        .on(db)
        .await?;
    assert_eq!((created.blog_id, created.name.as_str()), (7, "new"));
    let mut names: Vec<String> = post
        .related(Post::tags)
        .all()
        .on(db)
        .await?
        .into_iter()
        .map(|t| t.name)
        .collect();
    names.sort_unstable();
    assert_eq!(names, ["new", "rails"]);

    // `tags = [rust]`: the others leave, `rust` joins.
    take(&log);
    post.assoc(Post::tags)
        .replace(std::slice::from_ref(&rust))
        .on(db)
        .await?;
    let ph3 = format!("{} AND \"ck_post_tags\".\"post_id\" = {}", ph(1), ph(2));
    let sent = take(&log);
    assert_eq!(
        sent,
        [
            format!(
                r#"SELECT "ck_post_tags"."blog_id", "ck_post_tags"."id", "ck_post_tags"."post_id", "ck_post_tags"."tag_id" FROM "ck_post_tags" WHERE "ck_post_tags"."blog_id" = {ph3} AND EXISTS(SELECT 1 FROM "ck_tags" WHERE "ck_tags"."blog_id" = "ck_post_tags"."blog_id" AND "ck_tags"."id" = "ck_post_tags"."tag_id")"#
            ),
            // Rails' `delete_records`: the leaving tags' join rows in one `DELETE` by key.
            format!(
                r#"DELETE FROM "ck_post_tags" WHERE "ck_post_tags"."blog_id" = {ph3} AND (("ck_post_tags"."blog_id" = {} AND "ck_post_tags"."tag_id" = {}) OR ("ck_post_tags"."blog_id" = {} AND "ck_post_tags"."tag_id" = {}))"#,
                ph(3),
                ph(4),
                ph(5),
                ph(6)
            ),
            format!(
                r#"INSERT INTO "ck_post_tags" ("blog_id", "post_id", "tag_id") VALUES ({}, {}, {}) RETURNING "blog_id", "id", "post_id", "tag_id""#,
                ph(1),
                ph(2),
                ph(3)
            ),
        ]
    );
    let names: Vec<String> = post
        .related(Post::tags)
        .all()
        .on(db)
        .await?
        .into_iter()
        .map(|t| t.name)
        .collect();
    assert_eq!(names, ["rust"]);
    // The other blog's links are untouched by a clear of this post's.
    other.assoc(Post::tags).push(&foreign).on(db).await?;
    take(&log);
    assert_eq!(post.assoc(Post::tags).delete(&rust).on(db).await?, 1);
    let sent = take(&log);
    // Rails' `delete_all` of the join rows: one statement over the composite link, no read first.
    assert_eq!(
        sent,
        [format!(
            r#"DELETE FROM "ck_post_tags" WHERE "ck_post_tags"."blog_id" = {} AND "ck_post_tags"."post_id" = {} AND ("ck_post_tags"."blog_id" = {} AND "ck_post_tags"."tag_id" = {})"#,
            ph(1),
            ph(2),
            ph(3),
            ph(4)
        )]
    );
    assert_eq!(post.related(Post::tags).count().on(db).await?, 0);
    post.assoc(Post::tags).push(&rails).on(db).await?;
    take(&log);
    assert_eq!(post.assoc(Post::tags).clear().on(db).await?, 1);
    let sent = take(&log);
    assert_eq!(
        sent,
        [format!(
            r#"DELETE FROM "ck_post_tags" WHERE "ck_post_tags"."blog_id" = {} AND "ck_post_tags"."post_id" = {} AND EXISTS(SELECT 1 FROM "ck_tags" WHERE "ck_tags"."blog_id" = "ck_post_tags"."blog_id" AND "ck_tags"."id" = "ck_post_tags"."tag_id")"#,
            ph(1),
            ph(2)
        )]
    );
    // A join insert that fails rolls the whole `replace` back: the old link stays.
    post.assoc(Post::tags).push(&rails).on(db).await?;
    let bad = Tag::new()
        .set(Tag::blog_id, 7)
        .set(Tag::id, 999)
        .set(Tag::name, "bad")
        .create()
        .on(db)
        .await?;
    assert!(post
        .assoc(Post::tags)
        .replace(&[rust.clone(), bad])
        .on(db)
        .await
        .is_err());
    let names: Vec<String> = post
        .related(Post::tags)
        .all()
        .on(db)
        .await?
        .into_iter()
        .map(|t| t.name)
        .collect();
    assert_eq!(names, ["rails"]);
    post.assoc(Post::tags).clear().on(db).await?;
    assert_eq!(post.related(Post::tags).count().on(db).await?, 0);
    assert_eq!(other.related(Post::tags).count().on(db).await?, 1);
    // Read from the tag's side too.
    let back: Vec<String> = foreign
        .related(Tag::posts)
        .all()
        .on(db)
        .await?
        .into_iter()
        .map(|p| p.title)
        .collect();
    assert_eq!(back, ["q"]);
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    guide_composite_through(&db, &SQLITE_DDL, Dialect::Sqlite).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("ck_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    guide_composite_through(&db, &POSTGRES_DDL, Dialect::Postgres).await?;
    for table in ["ck_carts", "ck_posts", "ck_post_tags", "ck_tags"] {
        raw::execute(&format!("DROP TABLE {table}"))
            .run()
            .on(&db)
            .await?;
    }
    Ok(())
}
