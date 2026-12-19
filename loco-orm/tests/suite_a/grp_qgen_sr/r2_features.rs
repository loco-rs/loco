//! Relation state of unit R2 (D171): `Query::size`, `is_empty`, `many`, `has_none`,
//! `exactly_one`, `take` and the `Loaded` handle; `update_all` with nothing to set is an error.
//! SQL snapshots for SQLite and Postgres; the behaviour runs against SQLite always and Postgres
//! when `ORM_PG_URL` is set. `docs/guide/querying.md` §75 is `guide_relation_state`.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "r2_things")]
pub struct Thing {
    pub id: Id<Thing>,
    pub name: String,
}

const SQLITE_DDL: [&str; 1] =
    ["CREATE TABLE r2_things (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)"];
const POSTGRES_DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS r2_things",
    "CREATE TABLE r2_things (id bigserial PRIMARY KEY, name text NOT NULL)",
];

/// Rails `posts.many?`, `size`, `empty?`, `none?`, `one?` on a relation, and on a loaded one.
async fn guide_relation_state(db: &Db) -> Result<()> {
    let things = || Thing::query();
    assert_eq!(things().size().on(db).await?, 3);
    assert!(!things().is_empty().on(db).await?);
    assert!(things().many().on(db).await?);
    assert!(!things().limit(1).many().on(db).await?);
    assert!(!things().has_none().on(db).await?);
    assert!(
        Thing::filter(Thing::name.eq("Tea"))
            .exactly_one()
            .on(db)
            .await?
    );
    assert!(Thing::query().limit(0).is_empty().on(db).await?);
    // `take` adds no ORDER BY; `first` does.
    assert!(things().take().on(db).await?.is_some());
    // A loaded relation answers from its rows.
    let mut loaded = things().load().on(db).await?;
    assert!(loaded.loaded() && loaded.size() == 3 && loaded.many());
    assert!(loaded.one_of(|t| t.name == "Tea"));
    loaded.reset();
    assert!(!loaded.loaded() && loaded.is_empty());
    Ok(())
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    for name in ["Tea", "Coffee", "Mug"] {
        Thing::new().set(Thing::name, name).create().on(db).await?;
    }
    guide_relation_state(db).await?;
    // `update_all` with nothing to set is Rails' "Empty list of attributes to change".
    let none = Thing::query().all_rows().change().update_all().on(db).await;
    assert!(matches!(none, Err(Error::Configuration(_))), "{none:?}");
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("r2_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    raw::execute("DROP TABLE r2_things").run().on(&db).await?;
    Ok(())
}
