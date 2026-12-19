//! `create_fixtures` cache (D654): an unchanged, already-loaded set is skipped; a changed
//! one (or an invalidated cache) loads again.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::fixtures::{FixtureCache, Fixtures};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

#[model(table_name = "fxk_users")]
pub struct User {
    pub id: Id<User>,
    pub name: String,
}

async fn names(db: &Db) -> Result<Vec<String>> {
    let mut v: Vec<String> = User::query()
        .all()
        .on(db)
        .await?
        .into_iter()
        .map(|u| u.name)
        .collect();
    v.sort();
    Ok(v)
}

async fn every_check(db: &Db, dialect: Dialect) -> Result<()> {
    let pk = match dialect {
        Dialect::Sqlite => "INTEGER PRIMARY KEY",
        _ => "bigint PRIMARY KEY",
    };
    raw::execute("DROP TABLE IF EXISTS fxk_users")
        .run()
        .on(db)
        .await?;
    raw::execute(&format!(
        "CREATE TABLE fxk_users (id {pk}, name text NOT NULL)"
    ))
    .run()
    .on(db)
    .await?;

    let cache = FixtureCache::new();
    let one = Fixtures::new().table::<User>("a:\n  name: A\n")?;

    // First load writes; the second is skipped even though the data was changed meanwhile.
    assert_eq!(cache.load(&one).on(db).await?, Some(1));
    assert!(cache.loaded(&one));
    raw::execute("UPDATE fxk_users SET name = 'edited'")
        .run()
        .on(db)
        .await?;
    assert_eq!(
        cache.load(&one).on(db).await?,
        None,
        "unchanged set is skipped"
    );
    assert_eq!(names(db).await?, ["edited"]);

    // A changed set loads again, replacing the old rows.
    let two = Fixtures::new().table::<User>("a:\n  name: A\nb:\n  name: B\n")?;
    assert_ne!(one.fingerprint(), two.fingerprint());
    assert_eq!(cache.load(&two).on(db).await?, Some(2));
    assert_eq!(names(db).await?, ["A", "B"]);

    // Invalidation forces a reload of the same set.
    cache.invalidate();
    assert!(!cache.loaded(&two));
    raw::execute("UPDATE fxk_users SET name = 'edited'")
        .run()
        .on(db)
        .await?;
    assert_eq!(cache.load(&two).on(db).await?, Some(2));
    assert_eq!(names(db).await?, ["A", "B"]);

    // A clone shares the cache.
    let shared = cache.clone();
    assert_eq!(shared.load(&two).on(db).await?, None);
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
