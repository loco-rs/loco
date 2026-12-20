//! Fixture loads in one transaction, with `after_commit` hooks fired once after it commits (D656).
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use loco_orm::fixtures::Fixtures;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

#[model(table_name = "fxt_users")]
pub struct User {
    pub id: Id<User>,
    pub name: String,
}

#[model(table_name = "fxt_posts")]
#[belongs_to(user: User)]
pub struct Post {
    pub id: Id<Post>,
    pub user_id: Id<User>,
    pub title: String,
}

async fn count(db: &Db) -> Result<usize> {
    Ok(User::query().all().on(db).await?.len())
}

async fn every_check(db: &Db, dialect: Dialect) -> Result<()> {
    let (pk, int) = match dialect {
        Dialect::Sqlite => ("INTEGER PRIMARY KEY", "INTEGER"),
        _ => ("bigint PRIMARY KEY", "bigint"),
    };
    for t in ["fxt_posts", "fxt_users"] {
        raw::execute(&format!("DROP TABLE IF EXISTS {t}"))
            .run()
            .on(db)
            .await?;
    }
    raw::execute(&format!(
        "CREATE TABLE fxt_users (id {pk}, name text NOT NULL)"
    ))
    .run()
    .on(db)
    .await?;
    raw::execute(&format!(
        "CREATE TABLE fxt_posts (id {pk}, user_id {int} NOT NULL REFERENCES fxt_users(id), title text NOT NULL)"
    ))
    .run().on(db)
    .await?;

    let fired = Arc::new(AtomicUsize::new(0));
    let hook = {
        let fired = fired.clone();
        move || {
            fired.fetch_add(1, Ordering::SeqCst);
        }
    };

    // Atomic load: the hook fires once, after the commit, however many tables there are.
    let fx = Fixtures::new()
        .table::<User>("a:\n  name: A\nb:\n  name: B\n")?
        .table::<Post>("p:\n  user: a\n  title: T\n")?
        .refer(Post::user)
        .after_commit(hook.clone());
    assert_eq!(fx.load_atomic().on(db).await?, 3);
    assert_eq!(fired.load(Ordering::SeqCst), 1);
    assert_eq!(count(db).await?, 2);
    raw::execute("DELETE FROM fxt_posts").run().on(db).await?;
    raw::execute("DELETE FROM fxt_users").run().on(db).await?;

    // In the caller's transaction: nothing fires until that commits.
    let tx = db.begin().await?;
    fx.load_atomic().on(&tx).await?;
    assert_eq!(fired.load(Ordering::SeqCst), 1, "not before the commit");
    tx.commit().await?;
    assert_eq!(fired.load(Ordering::SeqCst), 2);
    raw::execute("DELETE FROM fxt_posts").run().on(db).await?;
    raw::execute("DELETE FROM fxt_users").run().on(db).await?;

    // A rolled-back caller transaction fires nothing and keeps nothing.
    let tx = db.begin().await?;
    fx.load_atomic().on(&tx).await?;
    tx.rollback().await?;
    assert_eq!(fired.load(Ordering::SeqCst), 2);
    assert_eq!(count(db).await?, 0);

    // A failing load (dangling foreign key) rolls the whole set back: the first table's rows are
    // not left behind, and nothing fires.
    let bad = Fixtures::new()
        .table::<User>("a:\n  name: A\n")?
        .table::<Post>("p:\n  user_id: 999\n  title: T\n")?
        .after_commit(hook);
    assert!(
        bad.load_atomic().on(db).await.is_err(),
        "dangling foreign key"
    );
    assert_eq!(fired.load(Ordering::SeqCst), 2);
    assert_eq!(count(db).await?, 0, "rolled back");
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, Dialect::Sqlite).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, Dialect::Postgres).await
}
