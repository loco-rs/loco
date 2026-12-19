//! Typed fixture accessors (D653): `Fixtures::get`/`get_all`/`all` and `Model::fixture`
//! (Rails' generated `users(:david)`), whose type comes from the model.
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
    let tx = db.begin().await?;
    fx.load().on(&tx).await?;

    // The accessor returns the loaded model, typed by the path.
    let david = User::fixture(&fx, "david").on(&tx).await?;
    assert_eq!(david.name, "David");
    assert_eq!(david.id.into_inner(), identify("david"));
    assert_eq!(Post::fixture(&fx, "first").on(&tx).await?.title, "One");

    // An unknown label is an error naming it; a label of another table is not found either.
    let err = User::fixture(&fx, "nobody")
        .on(&tx)
        .await
        .unwrap_err()
        .to_string();
    assert!(err.contains("nobody"), "{err}");
    assert!(Post::fixture(&fx, "david").on(&tx).await.is_err());

    // Several, in the order asked, and the whole table.
    let two: Vec<User> = fx.get_all(&["steve", "david"]).on(&tx).await?;
    assert_eq!(
        two.iter().map(|u| u.name.as_str()).collect::<Vec<_>>(),
        ["Steve", "David"]
    );
    let all: Vec<User> = fx.all().on(&tx).await?;
    assert_eq!(all.len(), 2);

    // Accessors read through to the database: a change after the load shows (Rails reloads
    // through accessors by default; test_reloading_fixtures_through_accessor_methods).
    raw::execute("UPDATE fxc_users SET name = 'Dave' WHERE name = 'David'")
        .run()
        .on(&tx)
        .await?;
    assert_eq!(User::fixture(&fx, "david").on(&tx).await?.name, "Dave");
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
