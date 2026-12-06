//! `Select::size`, `is_empty` and `many` (unit R5, D181): Rails' `size`, `empty?` and `many?`
//! on a relation that carries a `select(..)`. Behaviour (the SQL of each statement is compared by the conformance ports) on SQLite always and
//! Postgres when `ORM_PG_URL` is set. `docs/guide/querying.md` §84 is `guide_select_state`.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table = "r5_things")]
pub struct Thing {
    pub id: Id<Thing>,
    pub name: String,
    pub kind: String,
}

const SQLITE_DDL: [&str; 1] = ["CREATE TABLE r5_things (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, kind TEXT NOT NULL)"];
const POSTGRES_DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS r5_things",
    "CREATE TABLE r5_things (id bigserial PRIMARY KEY, name text NOT NULL, kind text NOT NULL)",
];

/// Rails `Thing.select(:name, :kind)` followed by `size`, `empty?` and `many?`.
async fn guide_select_state(db: &Db) -> Result<()> {
    let names = || Thing::query().select((Thing::name, Thing::kind));
    assert_eq!(names().size(db).await?, 3);
    assert!(!names().is_empty(db).await?);
    assert!(names().many(db).await?);
    // A distinct select counts the distinct rows.
    assert_eq!(Thing::query().distinct().select(Thing::kind).size(db).await?, 2);
    assert!(!Thing::query().limit(1).select(Thing::name).many(db).await?);
    assert!(Thing::query().limit(0).select(Thing::name).is_empty(db).await?);
    Ok(())
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run(db).await?;
    }
    for (name, kind) in [("Tea", "drink"), ("Coffee", "drink"), ("Mug", "ware")] {
        Thing::new().name(name).kind(kind).create(db).await?;
    }
    guide_select_state(db).await?;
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
        eprintln!("r5_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    raw::execute("DROP TABLE r5_things").run(&db).await?;
    Ok(())
}
