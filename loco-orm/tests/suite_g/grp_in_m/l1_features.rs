//! Unit L1 (D130): `in_batches` (a batch is a relation), `load_async`, and strict loading.
//! SQL snapshots for SQLite and Postgres; the behaviour runs against SQLite always and
//! Postgres when `ORM_PG_URL` is set. `docs/guide/querying.md` §65 is `guide_in_batches`.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::type_complexity
)]

use super::scratch;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{Batch, BatchOrder, Dialect};

#[model(table_name = "l1_posts")]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
    pub author_id: i64,
}

const SQLITE_DDL: [&str; 1] = [
    "CREATE TABLE l1_posts (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL, \
     author_id INTEGER NOT NULL, created_at TEXT, updated_at TEXT)",
];

const POSTGRES_DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS l1_posts",
    "CREATE TABLE l1_posts (id bigserial PRIMARY KEY, title text NOT NULL, author_id bigint NOT NULL, \
     created_at timestamp, updated_at timestamp)",
];

async fn seed(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    for n in 1..=5 {
        Post::new()
            .set(Post::title, format!("post {n}"))
            .set(Post::author_id, n % 2)
            .create()
            .on(db)
            .await?;
    }
    Ok(())
}

fn ids(batch: &Batch<Post>) -> Vec<i64> {
    batch.rows().unwrap().iter().map(|p| *p.id.get()).collect()
}

/// SQL snapshots: the relation of a range batch (`key > previous AND key <= last`) and of an
/// `IN` batch, on both dialects. The batches are those of a walk over keys 1..=5.
fn snapshots(range: &Batch<Post>, second: &Batch<Post>, constrained: &Batch<Post>) {
    let sql = |batch: &Batch<Post>, d| batch.relation().select(Post::id).to_sql(d).unwrap();
    assert_eq!(
        sql(range, Dialect::Sqlite),
        r#"SELECT "l1_posts"."id" FROM "l1_posts" WHERE "l1_posts"."id" <= ?"#
    );
    assert_eq!(
        sql(second, Dialect::Sqlite),
        r#"SELECT "l1_posts"."id" FROM "l1_posts" WHERE "l1_posts"."id" > ? AND "l1_posts"."id" <= ?"#
    );
    assert_eq!(
        sql(second, Dialect::Postgres),
        r#"SELECT "l1_posts"."id" FROM "l1_posts" WHERE "l1_posts"."id" > $1 AND "l1_posts"."id" <= $2"#
    );
    assert_eq!(
        sql(constrained, Dialect::Sqlite),
        r#"SELECT "l1_posts"."id" FROM "l1_posts" WHERE "l1_posts"."author_id" = ? AND "l1_posts"."id" IN (?, ?)"#
    );
    assert_eq!(
        sql(constrained, Dialect::Postgres),
        r#"SELECT "l1_posts"."id" FROM "l1_posts" WHERE "l1_posts"."author_id" = $1 AND "l1_posts"."id" IN ($2, $3)"#
    );
}

/// `Post.in_batches(of: 2)`: each batch is a relation; `update_all` / `delete_all` run per batch.
async fn guide_in_batches(db: &Db) -> Result<()> {
    let batches = Post::query()
        .batch_size(2)
        .in_batches()
        .all()
        .on(db)
        .await?;
    assert_eq!(
        batches.iter().map(Batch::len).collect::<Vec<_>>(),
        [2, 2, 1]
    );
    assert!(batches.iter().all(|b| !b.loaded()));
    let constrained = Post::filter(Post::author_id.eq(1))
        .batch_size(2)
        .in_batches()
        .all()
        .on(db)
        .await?;
    assert_eq!(constrained.len(), 2);
    snapshots(&batches[0], &batches[1], &constrained[0]);
    // Loaded batches carry their rows.
    let loaded = Post::query()
        .batch_size(2)
        .in_batches()
        .load(true)
        .all()
        .on(db)
        .await?;
    assert_eq!(
        loaded.iter().map(ids).collect::<Vec<_>>(),
        vec![vec![1, 2], vec![3, 4], vec![5]]
    );
    // Descending, bounded by `start` and `finish`.
    let walked = Post::query()
        .batch_size(2)
        .in_batches()
        .order(BatchOrder::Desc)
        .start(4)
        .finish(2)
        .load(true)
        .all()
        .on(db)
        .await?;
    assert_eq!(
        walked.iter().map(ids).collect::<Vec<_>>(),
        vec![vec![4, 3], vec![2]]
    );
    // `first` stops the walk after one batch.
    assert_eq!(
        Post::query()
            .batch_size(2)
            .in_batches()
            .first()
            .on(db)
            .await?
            .map(|b| b.len()),
        Some(2)
    );
    // A query with an order of its own can refuse to drop it.
    let refused = Post::query()
        .order(Post::title)
        .batch_size(2)
        .in_batches()
        .error_on_ignore(true);
    assert!(matches!(
        refused.each(async |_| Ok(())).on(db).await,
        Err(Error::Configuration(_))
    ));
    // Rows already in memory are sliced with no statement.
    let rows = Post::query().all().on(db).await?;
    let slices = loco_orm::loaded_batches(rows, 2, None, None, BatchOrder::Desc);
    assert_eq!(slices.iter().map(Vec::len).collect::<Vec<_>>(), [2, 2, 1]);
    Ok(())
}

/// `Post.where(..).load_async`: a handle that is read later.
async fn guide_load_async(db: &Db) -> Result<()> {
    let mut posts = Post::filter(Post::author_id.eq(1))
        .order(Post::id)
        .load_async()
        .on(db)
        .await
        .unwrap();
    assert!(posts.is_scheduled() && posts.loaded() && posts.is_async());
    // Two queries in flight together, read together.
    let mut count = Post::query().count_async().on(db).await.unwrap();
    let (rows, count) = tokio::join!(posts.get(), count.get());
    assert_eq!((rows?.len(), *count?), (3, 5));
    assert!(!posts.is_scheduled());
    // Under a null executor the load happens at the call.
    let now = Post::query().load_now().on(db).await?;
    assert!(!now.is_scheduled() && !now.is_async());
    // A transaction holds its connection: the query runs when the handle is read.
    db.transaction(async |tx| {
        let mut posts = Post::query().load_async().on(tx).await.unwrap();
        assert!(posts.is_scheduled() && !posts.is_background());
        assert_eq!(posts.size().await?, 5);
        Ok(())
    })
    .await?;
    let mut reset = Post::query().load_async().on(db).await.unwrap();
    reset.reset();
    assert!(!reset.is_scheduled() && !reset.loaded());
    Ok(())
}

/// A limit of zero walks nothing, whichever way batches are cut.
async fn zero_limit(db: &Db) -> Result<()> {
    for ranges in [false, true] {
        let n = Post::query()
            .limit(0)
            .batch_size(2)
            .in_batches()
            .use_ranges(ranges)
            .each(async |_| Ok(()))
            .on(db)
            .await?;
        assert_eq!(n, 0);
    }
    Ok(())
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    seed(db, ddl).await?;
    guide_in_batches(db).await?;
    guide_load_async(db).await?;
    zero_limit(db).await?;
    // Bulk writes per batch.
    let n = Post::query()
        .batch_size(2)
        .in_batches()
        .update_all(|c| c.set(Post::title, "x"))
        .on(db)
        .await?;
    assert_eq!(n, 5);
    assert_eq!(Post::filter(Post::title.eq("x")).count().on(db).await?, 5);
    let n = Post::filter(Post::id.gt(Id::new(2)))
        .batch_size(2)
        .in_batches()
        .delete_all()
        .on(db)
        .await?;
    assert_eq!(n, 3);
    assert_eq!(Post::query().count().on(db).await?, 2);
    // A model with no `updated_at` has nothing to touch.
    assert_eq!(
        Post::query()
            .batch_size(2)
            .in_batches()
            .touch_all(None)
            .on(db)
            .await?,
        0
    );
    assert_eq!(
        Post::query()
            .batch_size(2)
            .in_batches()
            .delete_all()
            .on(db)
            .await?,
        2
    );
    assert_eq!(
        Post::query()
            .batch_size(2)
            .in_batches()
            .delete_all()
            .on(db)
            .await?,
        0
    );
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    Box::pin(every_check(&db, &SQLITE_DDL)).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("l1_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    Box::pin(every_check(&db, &POSTGRES_DDL)).await?;
    raw::execute("DROP TABLE l1_posts").run().on(&db).await?;
    Ok(())
}

/// A file-backed SQLite pool can run statements concurrently, so `load_async` spawns; an
/// in-memory one (either spelling) is a pool of one and loads on first read.
#[tokio::test]
async fn file_backed_sqlite_spawns() -> Result<()> {
    let path = scratch::path(format!("l1_async_{}.db", std::process::id()));
    let url = format!("sqlite://{}?mode=rwc", path.display());
    let db = Db::connect(&url).await?;
    assert!(db.supports_concurrent_connections());
    seed(&db, &SQLITE_DDL).await?;
    let mut posts = Post::query()
        .order(Post::id)
        .load_async()
        .on(&db)
        .await
        .unwrap();
    assert!(posts.is_background() && posts.is_scheduled());
    assert_eq!(posts.size().await?, 5);
    assert!(!posts.is_scheduled());
    assert_eq!(
        Post::query()
            .count_async()
            .on(&db)
            .await
            .unwrap()
            .wait()
            .await?,
        5
    );
    drop(posts);
    drop(db);
    let _ = std::fs::remove_file(&path);
    for url in [
        "sqlite::memory:",
        "sqlite://file:l1mem?mode=memory&cache=shared",
    ] {
        let memory = Db::connect(url).await?;
        assert!(!memory.supports_concurrent_connections(), "{url}");
        seed(&memory, &SQLITE_DDL).await?;
        let posts = Post::query().load_async().on(&memory).await.unwrap();
        assert!(!posts.is_background());
        assert_eq!(posts.wait().await?.len(), 5);
    }
    Ok(())
}
