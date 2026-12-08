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

const SQLITE_DDL: [&str; 3] = [
    "CREATE TABLE kq_clothing (id INTEGER PRIMARY KEY AUTOINCREMENT, clothing_type TEXT NOT NULL, color TEXT NOT NULL, size TEXT, description TEXT)",
    "CREATE TABLE kq_comments (id INTEGER PRIMARY KEY AUTOINCREMENT, blog_id INTEGER, body TEXT)",
    "CREATE TABLE kq_posts (id INTEGER PRIMARY KEY AUTOINCREMENT, blog_id INTEGER, body TEXT)",
];
const POSTGRES_DDL: [&str; 6] = [
    "DROP TABLE IF EXISTS kq_clothing",
    "DROP TABLE IF EXISTS kq_comments",
    "DROP TABLE IF EXISTS kq_posts",
    "CREATE TABLE kq_clothing (id bigserial PRIMARY KEY, clothing_type text NOT NULL, color text NOT NULL, size text, description text)",
    "CREATE TABLE kq_comments (id bigserial PRIMARY KEY, blog_id integer, body text)",
    "CREATE TABLE kq_posts (id bigserial PRIMARY KEY, blog_id integer, body text)",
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

async fn every_check(db: &Db, ddl: &[&str], dialect: Dialect) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run(db).await?;
    }
    guide_query_constraints(db, dialect).await?;
    guide_nullable_constraint(db).await?;
    guide_nullable_key(db).await?;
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
    Ok(())
}
