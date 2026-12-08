//! `query_constraints` (unit KQ, D251): `#[model(query_constraints = (a, b))]`, SPEC §2.2. A row is
//! addressed for `update`, `reload`, `delete` by those columns instead of its key; a constraint
//! field may be nullable (`IS NULL`), the key stays what `find` and relations use. SQLite always,
//! Postgres when `ORM_PG_URL` is set. `docs/guide/querying.md` §139 is `guide_query_constraints`.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;
use std::sync::{Arc, Mutex};

/// Rails `ClothingItem` (`query_constraints :clothing_type, :color`): keyed by `id`, addressed by
/// the two columns.
#[model(table = "kq_clothing", query_constraints = (clothing_type, color))]
pub struct Clothing {
    pub id: i64,
    pub clothing_type: String,
    pub color: String,
    pub size: Option<String>,
    pub description: Option<String>,
}

/// Rails `Sharded::Comment` (`query_constraints :blog_id, :id`): `blog_id` is nullable, so a
/// comment taken off its blog is still addressed (`blog_id IS NULL AND id = ?`).
#[model(table = "kq_comments", query_constraints = (blog_id, id))]
pub struct Comment {
    pub id: i64,
    pub blog_id: Option<i32>,
    pub body: Option<String>,
}

/// A composite key with a nullable component (`Sharded::Comment`: `blog_id` is NULL once the comment
/// is taken off its blog). The table's own key is `id`; the model is addressed by `(blog_id, id)`.
#[model(table = "kq_posts", key = (blog_id, id))]
pub struct Post {
    pub blog_id: Option<i32>,
    #[column(default)]
    pub id: i64,
    pub body: Option<String>,
}

/// Rails `Cart`: `self.primary_key = [:shop_id, :id]` over a table whose columns run `id, shop_id`:
/// the key names its fields in the order Rails does, not in the order the struct declares them.
#[model(table = "kq_carts", key = (shop_id, id))]
pub struct Cart {
    pub id: i64,
    pub shop_id: i64,
    pub title: Option<String>,
}

/// `Sharded::BlogPost` / `BlogPostTag` / `Tag`: a `has_many :tags, through: :blog_post_tags` whose
/// two links each name two columns, and share `blog_id`.
#[model(table = "kq_tposts", key = (blog_id, id))]
#[has_many(joins: TJoin, foreign_key = (blog_id, post_id))]
#[has_many(tags: TTag, through = joins, source = tag)]
pub struct TPost {
    pub blog_id: i32,
    #[column(default)]
    pub id: i64,
    pub title: Option<String>,
}

#[model(table = "kq_ttags", key = (blog_id, id))]
pub struct TTag {
    pub blog_id: i32,
    #[column(default)]
    pub id: i64,
    pub name: Option<String>,
}

#[model(table = "kq_tjoins", key = (blog_id, id))]
#[belongs_to(tag: TTag, foreign_key = (blog_id, tag_id))]
pub struct TJoin {
    pub blog_id: i32,
    #[column(default)]
    pub id: i64,
    pub post_id: Option<i64>,
    pub tag_id: Option<i64>,
}

const SQLITE_DDL: [&str; 7] = [
    "CREATE TABLE kq_clothing (id INTEGER PRIMARY KEY AUTOINCREMENT, clothing_type TEXT NOT NULL, color TEXT NOT NULL, size TEXT, description TEXT)",
    "CREATE TABLE kq_comments (id INTEGER PRIMARY KEY AUTOINCREMENT, blog_id INTEGER, body TEXT)",
    "CREATE TABLE kq_posts (id INTEGER PRIMARY KEY AUTOINCREMENT, blog_id INTEGER, body TEXT)",
    "CREATE TABLE kq_carts (id INTEGER NOT NULL, shop_id INTEGER NOT NULL, title TEXT, PRIMARY KEY (shop_id, id))",
    "CREATE TABLE kq_tposts (id INTEGER PRIMARY KEY AUTOINCREMENT, blog_id INTEGER NOT NULL, title TEXT)",
    "CREATE TABLE kq_ttags (id INTEGER PRIMARY KEY AUTOINCREMENT, blog_id INTEGER NOT NULL, name TEXT)",
    "CREATE TABLE kq_tjoins (id INTEGER PRIMARY KEY AUTOINCREMENT, blog_id INTEGER NOT NULL, post_id INTEGER, tag_id INTEGER)",
];
const POSTGRES_DDL: [&str; 14] = [
    "DROP TABLE IF EXISTS kq_clothing",
    "DROP TABLE IF EXISTS kq_comments",
    "DROP TABLE IF EXISTS kq_posts",
    "DROP TABLE IF EXISTS kq_carts",
    "DROP TABLE IF EXISTS kq_tposts",
    "DROP TABLE IF EXISTS kq_ttags",
    "DROP TABLE IF EXISTS kq_tjoins",
    "CREATE TABLE kq_clothing (id bigserial PRIMARY KEY, clothing_type text NOT NULL, color text NOT NULL, size text, description text)",
    "CREATE TABLE kq_comments (id bigserial PRIMARY KEY, blog_id integer, body text)",
    "CREATE TABLE kq_posts (id bigserial PRIMARY KEY, blog_id integer, body text)",
    "CREATE TABLE kq_carts (id bigint NOT NULL, shop_id bigint NOT NULL, title text, PRIMARY KEY (shop_id, id))",
    "CREATE TABLE kq_tposts (id bigserial PRIMARY KEY, blog_id integer NOT NULL, title text)",
    "CREATE TABLE kq_ttags (id bigserial PRIMARY KEY, blog_id integer NOT NULL, name text)",
    "CREATE TABLE kq_tjoins (id bigserial PRIMARY KEY, blog_id integer NOT NULL, post_id bigint, tag_id bigint)",
];

/// The statements the block sent, in order.
async fn sent<T>(
    log: &Arc<Mutex<Vec<String>>>,
    block: impl std::future::Future<Output = Result<T>>,
) -> Result<(T, Vec<String>)> {
    log.lock().unwrap().clear();
    let value = block.await?;
    Ok((value, log.lock().unwrap().clone()))
}

/// The row address is the declared columns, in the order declared, on `update`, `reload` and
/// `delete`; the key (`id`) is not in the `WHERE`.
async fn guide_query_constraints(db: &Db, dialect: Dialect) -> Result<()> {
    let log = Arc::new(Mutex::new(Vec::new()));
    let hook = Arc::clone(&log);
    db.on_statement(move |event| hook.lock().unwrap().push(event.sql().to_owned()));
    let ph = |n: usize| {
        if dialect == Dialect::Sqlite {
            "?".to_owned()
        } else {
            format!("${n}")
        }
    };
    let both = |first: usize| {
        format!(
            r#""kq_clothing"."clothing_type" = {} AND "kq_clothing"."color" = {}"#,
            ph(first),
            ph(first + 1)
        )
    };
    let shirt = Clothing::new()
        .clothing_type("shirt")
        .color("green")
        .create(db)
        .await?;
    assert_eq!(
        Clothing::query_constraints_list(),
        Some(&["clothing_type", "color"][..])
    );

    let select = r#"SELECT "kq_clothing"."id", "kq_clothing"."clothing_type", "kq_clothing"."color", "kq_clothing"."size", "kq_clothing"."description" FROM "kq_clothing""#;
    let (_, reload) = sent(&log, shirt.reload(db)).await?;
    assert_eq!(
        reload,
        [format!("{select} WHERE {} LIMIT {}", both(1), ph(3))]
    );

    // `find` reads the key, not the constraints.
    let (_, find) = sent(&log, Clothing::find(shirt.id, db)).await?;
    assert_eq!(
        find,
        [format!(
            r#"{select} WHERE "kq_clothing"."id" = {} LIMIT {}"#,
            ph(1),
            ph(2)
        )]
    );

    let (lovely, update) = sent(
        &log,
        shirt
            .clone()
            .change()
            .description("Lovely green t-shirt")
            .update(db),
    )
    .await?;
    assert_eq!(
        update,
        [format!(
            r#"UPDATE "kq_clothing" SET "description" = {} WHERE {} RETURNING "id", "clothing_type", "color", "size", "description""#,
            ph(1),
            both(2)
        )]
    );

    // A constraint column changes: SET names the new value, WHERE the one the record was read with.
    let (blue, moved) = sent(&log, lovely.clone().change().color("blue").update(db)).await?;
    assert_eq!(blue.color, "blue");
    assert_eq!(
        moved,
        [format!(
            r#"UPDATE "kq_clothing" SET "color" = {} WHERE {} RETURNING "id", "clothing_type", "color", "size", "description""#,
            ph(1),
            both(2)
        )]
    );
    assert_eq!(Clothing::find(shirt.id, db).await?.color, "blue");

    let (_, delete) = sent(&log, blue.delete(db)).await?;
    assert_eq!(
        delete,
        [format!(r#"DELETE FROM "kq_clothing" WHERE {}"#, both(1))]
    );
    assert_eq!(Clothing::query().count(db).await?, 0);
    Ok(())
}

/// A nullable constraint column is matched with `IS NULL`: a comment off its blog is still found
/// again, updated and deleted by its address.
async fn guide_nullable_constraint(db: &Db) -> Result<()> {
    let log = Arc::new(Mutex::new(Vec::new()));
    let hook = Arc::clone(&log);
    db.on_statement(move |event| hook.lock().unwrap().push(event.sql().to_owned()));
    let comment = Comment::new()
        .blog_id(Some(7))
        .body("Great")
        .create(db)
        .await?;
    assert_eq!(comment.blog_id, Some(7));

    // Taken off its blog: the write addresses the row by the blog it had.
    let (orphan, off) = sent(&log, comment.clone().change().blog_id(None).update(db)).await?;
    assert_eq!(orphan.blog_id, None);
    assert!(off[0].contains(r#""kq_comments"."blog_id" = "#), "{off:?}");

    // The record now holds NULL: reload, update and delete use `IS NULL`.
    let (read, reload) = sent(&log, orphan.reload(db)).await?;
    assert_eq!(read, orphan);
    assert!(
        reload[0].contains(r#""kq_comments"."blog_id" IS NULL AND "kq_comments"."id" = "#),
        "{reload:?}"
    );
    let (renamed, update) = sent(&log, orphan.change().body("Still great").update(db)).await?;
    assert_eq!(renamed.body.as_deref(), Some("Still great"));
    assert!(
        update[0].contains(r#"WHERE "kq_comments"."blog_id" IS NULL AND "kq_comments"."id" = "#),
        "{update:?}"
    );
    assert_eq!(
        Comment::find(comment.id, db).await?.body.as_deref(),
        Some("Still great")
    );
    let (_, delete) = sent(&log, renamed.delete(db)).await?;
    assert!(
        delete[0].contains(r#""kq_comments"."blog_id" IS NULL"#),
        "{delete:?}"
    );
    assert_eq!(Comment::query().count(db).await?, 0);
    Ok(())
}

/// A nullable key component: the key is `(Option<i32>, i64)`, a NULL component is `IS NULL` in
/// `find`, `reload`, `update`, `delete` and a key list, and a row with one is read back.
async fn guide_nullable_key(db: &Db) -> Result<()> {
    let log = Arc::new(Mutex::new(Vec::new()));
    let hook = Arc::clone(&log);
    db.on_statement(move |event| hook.lock().unwrap().push(event.sql().to_owned()));
    let orphan = Post::new().body("Alone").create(db).await?;
    assert_eq!(orphan.blog_id, None);
    let homed = Post::new().blog_id(Some(3)).body("Home").create(db).await?;
    assert_eq!(orphan.key().0, (None, orphan.id));
    assert_eq!(homed.key().0, (Some(3), homed.id));

    let (found, find) = sent(&log, Post::find((None, orphan.id), db)).await?;
    assert_eq!(found, orphan);
    assert!(
        find[0].contains(r#"WHERE "kq_posts"."blog_id" IS NULL AND "kq_posts"."id" = "#),
        "{find:?}"
    );
    // A key that names the wrong half is no row, as no NULL component equals a value.
    assert!(Post::find((Some(3), orphan.id), db).await.is_err());
    let many = Post::find_many([(None, orphan.id), (Some(3), homed.id)], db).await?;
    assert_eq!(many, [orphan.clone(), homed.clone()]);
    assert!(Post::query().contains((None, orphan.id), db).await?);

    let (moved, update) =
        sent(&log, orphan.clone().change().body("Still alone").update(db)).await?;
    assert_eq!(moved.body.as_deref(), Some("Still alone"));
    assert!(
        update[0].contains(r#"WHERE "kq_posts"."blog_id" IS NULL AND "kq_posts"."id" = "#),
        "{update:?}"
    );
    assert_eq!(moved.reload(db).await?, moved);
    moved.delete(db).await?;
    assert_eq!(Post::query().count(db).await?, 1);
    Ok(())
}

/// The key names its fields in the order Rails does: `first` orders by `shop_id, id`, a key is
/// `(shop_id, id)`, and an upsert names the same conflict target.
async fn guide_key_order(db: &Db) -> Result<()> {
    Cart::new().id(1).shop_id(2).title("b").create(db).await?;
    Cart::new().id(2).shop_id(1).title("a").create(db).await?;
    Cart::new().id(1).shop_id(1).title("c").create(db).await?;
    let first = Cart::query().first(db).await?.unwrap();
    assert_eq!(first.key().0, (1, 1));
    let last = Cart::query().last(db).await?.unwrap();
    assert_eq!(last.key().0, (2, 1));
    let found = Cart::find((2, 1), db).await?;
    assert_eq!((found.shop_id, found.id), (2, 1));
    Cart::upsert(Cart::new().id(1).shop_id(2).title("b2"))
        .on_conflict((Cart::shop_id, Cart::id))
        .update_all_columns()
        .run(db)
        .await?;
    assert_eq!(Cart::find((2, 1), db).await?.title.as_deref(), Some("b2"));
    assert_eq!(Cart::query().count(db).await?, 3);
    Ok(())
}

/// A `through` over two composite links writes the join row with both: the owner's key, then the
/// target's (the shared `blog_id` once), and unlinks by both.
async fn guide_composite_through(db: &Db) -> Result<()> {
    let post = TPost::new().blog_id(7).title("Post").create(db).await?;
    let rails = TTag::new().blog_id(7).name("rails").create(db).await?;
    let rust = TTag::new().blog_id(7).name("rust").create(db).await?;
    // `post.tags << tag`
    let join = post.assoc(TPost::tags).push(&rails, db).await?;
    assert_eq!(
        (join.blog_id, join.post_id, join.tag_id),
        (7, Some(post.id), Some(rails.id))
    );
    assert_eq!(post.related(TPost::tags).all(db).await?, [rails.clone()]);
    // `post.tags = [rails, rust]` adds the missing link; `[rust]` drops the other.
    post.assoc(TPost::tags)
        .replace(&[rails.clone(), rust.clone()], db)
        .await?;
    let both = post.related(TPost::tags).order_by(TTag::id).all(db).await?;
    assert_eq!(both, [rails.clone(), rust.clone()]);
    post.assoc(TPost::tags).replace(&[rust.clone()], db).await?;
    assert_eq!(post.related(TPost::tags).all(db).await?, [rust.clone()]);
    // `post.tags.create(..)` inserts the tag, then the join row.
    let made = post
        .assoc(TPost::tags)
        .create(TTag::new().blog_id(7).name("sql"), db)
        .await?;
    assert_eq!(TJoin::query().count(db).await?, 2);
    // `post.tags.delete(tag)` then `post.tags = []`; the tags stay.
    assert_eq!(post.assoc(TPost::tags).delete(&made, db).await?, 1);
    post.assoc(TPost::tags).replace(&[], db).await?;
    assert_eq!(post.related(TPost::tags).all(db).await?, Vec::<TTag>::new());
    assert_eq!(TJoin::query().count(db).await?, 0);
    assert_eq!(TTag::query().count(db).await?, 3);
    // `post.tags.clear`
    post.assoc(TPost::tags).push(&rails, db).await?;
    assert_eq!(post.assoc(TPost::tags).clear(db).await?, 1);
    Ok(())
}

async fn every_check(db: &Db, ddl: &[&str], dialect: Dialect) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run(db).await?;
    }
    guide_query_constraints(db, dialect).await?;
    guide_nullable_constraint(db).await?;
    guide_nullable_key(db).await?;
    guide_key_order(db).await?;
    guide_composite_through(db).await?;
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL, Dialect::Sqlite).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = std::env::var("ORM_PG_URL") else {
        eprintln!("kq_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL, Dialect::Postgres).await?;
    raw::execute("DROP TABLE kq_clothing").run(&db).await?;
    raw::execute("DROP TABLE kq_comments").run(&db).await?;
    raw::execute("DROP TABLE kq_posts").run(&db).await?;
    raw::execute("DROP TABLE kq_carts").run(&db).await?;
    raw::execute("DROP TABLE kq_tposts").run(&db).await?;
    raw::execute("DROP TABLE kq_ttags").run(&db).await?;
    raw::execute("DROP TABLE kq_tjoins").run(&db).await?;
    Ok(())
}
