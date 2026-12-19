//! Fixtures into named database handles (D657): per-name sets and one set into every shard.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::fixtures::{FixtureSets, Fixtures};
use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "fxm_users")]
pub struct User {
    pub id: Id<User>,
    pub name: String,
}

#[model(table_name = "fxm_dogs")]
pub struct Dog {
    pub id: Id<Dog>,
    pub name: String,
}

async fn schema(db: &Db) -> Result<()> {
    for sql in [
        "DROP TABLE IF EXISTS fxm_users",
        "DROP TABLE IF EXISTS fxm_dogs",
    ] {
        raw::execute(sql).run().on(db).await?;
    }
    let pk = match db.dialect() {
        loco_orm::Dialect::Sqlite => "INTEGER PRIMARY KEY",
        _ => "bigint PRIMARY KEY",
    };
    raw::execute(&format!(
        "CREATE TABLE fxm_users (id {pk}, name text NOT NULL)"
    ))
    .run()
    .on(db)
    .await?;
    raw::execute(&format!(
        "CREATE TABLE fxm_dogs (id {pk}, name text NOT NULL)"
    ))
    .run()
    .on(db)
    .await?;
    Ok(())
}

async fn every_check(primary: &Db, animals: &Db, separate: bool) -> Result<()> {
    schema(primary).await?;
    schema(animals).await?;

    let sets = FixtureSets::new()
        .on(
            "primary",
            Fixtures::new().table::<User>("david:\n  name: David\n")?,
        )
        .on(
            "animals",
            Fixtures::new().table::<Dog>("rex:\n  name: Rex\nfido:\n  name: Fido\n")?,
        );
    let loaded = sets
        .load(&[("primary", primary), ("animals", animals)])
        .await?;
    assert_eq!(
        loaded,
        [("primary".to_string(), 1), ("animals".to_string(), 2)]
    );
    assert_eq!(User::query().all().on(primary).await?.len(), 1);
    assert_eq!(Dog::query().all().on(animals).await?.len(), 2);

    // Handle/set mismatches are named, and nothing is written.
    raw::execute("DELETE FROM fxm_users")
        .run()
        .on(primary)
        .await?;
    let err = sets
        .load(&[("primary", primary)])
        .await
        .unwrap_err()
        .to_string();
    assert!(err.contains("animals"), "{err}");
    let err = sets
        .load(&[
            ("primary", primary),
            ("animals", animals),
            ("extra", animals),
        ])
        .await
        .unwrap_err()
        .to_string();
    assert!(err.contains("extra"), "{err}");
    assert_eq!(User::query().all().on(primary).await?.len(), 0);

    // One set into every shard (two handles to one PG database would collide on the keys,
    // so there it is one handle).
    raw::execute("DELETE FROM fxm_users")
        .run()
        .on(animals)
        .await?;
    let shared = Fixtures::new().table::<User>("a:\n  name: A\n")?;
    let handles: Vec<(&str, &Db)> = if separate {
        vec![("one", primary), ("two", animals)]
    } else {
        vec![("one", primary)]
    };
    let counts = shared.load_each(&handles).await?;
    assert_eq!(counts.len(), handles.len());
    assert!(counts.iter().all(|(_, n)| *n == 1));
    assert_eq!(User::query().all().on(primary).await?.len(), 1);
    assert_eq!(User::query().all().on(animals).await?.len(), 1);
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let a = Db::connect("sqlite::memory:").await?;
    let b = Db::connect("sqlite::memory:").await?;
    every_check(&a, &b, true).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        return Ok(());
    };
    // Two handles to one database: they share the tables.
    let a = Db::connect(&url).await?;
    let b = Db::connect(&url).await?;
    every_check(&a, &b, false).await
}
