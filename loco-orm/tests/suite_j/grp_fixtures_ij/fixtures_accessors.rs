//! Typed fixture accessors (D653): `Fixtures::get`/`get_all`/`all` and `fixture_accessors!`
//! (Rails' generated `users(:david)`).
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::fixtures::{identify, Fixtures};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

#[model(table_name = "fxc_users")]
pub struct User {
    pub id: Id<User>,
    pub name: String,
}

#[model(table_name = "fxc_posts")]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
}

loco_orm::fixture_accessors! {
    struct Seeds { users: User, posts: Post }
}

async fn every_check(db: &Db, dialect: Dialect) -> Result<()> {
    let pk = match dialect {
        Dialect::Sqlite => "INTEGER PRIMARY KEY",
        _ => "bigint PRIMARY KEY",
    };
    for t in ["fxc_users", "fxc_posts"] {
        raw::execute(&format!("DROP TABLE IF EXISTS {t}"))
            .run()
            .on(db)
            .await?;
    }
    raw::execute(&format!(
        "CREATE TABLE fxc_users (id {pk}, name text NOT NULL)"
    ))
    .run()
    .on(db)
    .await?;
    raw::execute(&format!(
        "CREATE TABLE fxc_posts (id {pk}, title text NOT NULL)"
    ))
    .run()
    .on(db)
    .await?;

    let fx = Fixtures::new()
        .table::<User>("david:\n  name: David\nsteve:\n  name: Steve\n")?
        .table::<Post>("first:\n  title: One\n")?;
    let seeds = Seeds::new(fx);
    let tx = db.begin().await?;
    seeds.load().on(&tx).await?;

    // The generated accessors return the loaded model.
    let david = seeds.users("david").on(&tx).await?;
    assert_eq!(david.name, "David");
    assert_eq!(david.id.into_inner(), identify("david"));
    assert_eq!(seeds.posts("first").on(&tx).await?.title, "One");

    // An unknown label is an error naming it; a label of another table is not found either.
    let err = seeds.users("nobody").on(&tx).await.unwrap_err().to_string();
    assert!(err.contains("nobody"), "{err}");
    assert!(seeds.posts("david").on(&tx).await.is_err());

    // Several, in the order asked, and the whole table.
    let two: Vec<User> = seeds
        .fixtures()
        .get_all(&["steve", "david"])
        .on(&tx)
        .await?;
    assert_eq!(
        two.iter().map(|u| u.name.as_str()).collect::<Vec<_>>(),
        ["Steve", "David"]
    );
    let all: Vec<User> = seeds.fixtures().all().on(&tx).await?;
    assert_eq!(all.len(), 2);

    // Accessors read through to the database: a change after the load shows (Rails reloads
    // through accessors by default; test_reloading_fixtures_through_accessor_methods).
    raw::execute("UPDATE fxc_users SET name = 'Dave' WHERE name = 'David'")
        .run()
        .on(&tx)
        .await?;
    assert_eq!(seeds.users("david").on(&tx).await?.name, "Dave");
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
