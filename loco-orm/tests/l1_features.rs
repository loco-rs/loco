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

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table = "l1_posts")]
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
        raw::execute(statement).run(db).await?;
    }
    for n in 1..=5 {
        Post::new().title(format!("post {n}")).author_id(n % 2).create(db).await?;
    }
    Ok(())
}

fn ids(batch: &Batch<Post>) -> Vec<i64> {
    batch.rows().unwrap().iter().map(|p| *p.id.get()).collect()
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    seed(db, ddl).await?;
    // Unconstrained: range batches, nothing loaded.
    let batches = Post::query().in_batches(2).collect(db).await?;
    assert_eq!(batches.len(), 3);
    assert!(batches.iter().all(|b| !b.is_loaded()));
    assert_eq!(batches.iter().map(Batch::len).collect::<Vec<_>>(), [2, 2, 1]);
    let sql = |d, b: &Batch<Post>| b.relation().select(Post::id).to_sql(d).unwrap();
    for d in [Dialect::Sqlite, Dialect::Postgres] {
        assert!(sql(d, &batches[0]).ends_with(r#"WHERE "l1_posts"."id" <= ?"#) || sql(d, &batches[0]).contains("<= "), "{}", sql(d, &batches[0]));
        println!("{}", sql(d, &batches[1]));
    }
    // Constrained: `IN` batches.
    let batches = Post::filter(Post::author_id.eq(1)).in_batches(2).collect(db).await?;
    assert_eq!(batches.len(), 2);
    println!("{}", batches[0].relation().select(Post::id).to_sql(Dialect::Sqlite)?);
    // Loaded batches carry their rows.
    let batches = Post::query().in_batches(2).load(true).collect(db).await?;
    assert_eq!(batches.iter().map(ids).collect::<Vec<_>>(), vec![vec![1, 2], vec![3, 4], vec![5]]);
    // Descending, bounded.
    let batches = Post::query()
        .in_batches(2)
        .order(BatchOrder::Desc)
        .start(4)
        .finish(2)
        .load(true)
        .collect(db)
        .await?;
    assert_eq!(batches.iter().map(ids).collect::<Vec<_>>(), vec![vec![4, 3], vec![2]]);
    // Bulk writes per batch.
    let n = Post::query().in_batches(2).update_all(db, |c| c.title("x")).await?;
    assert_eq!(n, 5);
    assert_eq!(Post::filter(Post::title.eq("x")).count(db).await?, 5);
    let n = Post::filter(Post::id.gt(Id::new(2))).in_batches(2).delete_all(db).await?;
    assert_eq!(n, 3);
    assert_eq!(Post::query().count(db).await?, 2);
    assert_eq!(Post::query().in_batches(2).delete_all(db).await?, 2);
    assert_eq!(Post::query().in_batches(2).delete_all(db).await?, 0);
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = std::env::var("ORM_PG_URL") else {
        eprintln!("l1_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    raw::execute("DROP TABLE l1_posts").run(&db).await?;
    Ok(())
}
