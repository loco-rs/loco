//! Fixtures follow-ups to D802 (D649): `composite_identify`, and a Postgres serial sequence
//! moved past the fixture ids so the next plain insert does not collide.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::fixtures::{composite_identify, identify, Fixtures};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

#[model(table_name = "fxs_things")]
pub struct Thing {
    pub id: Id<Thing>,
    pub name: String,
}

const THINGS: &str = "
first:
  name: one
second:
  name: two
";

#[test]
fn composite_identify_follows_rails() {
    let ids = composite_identify("foo", 3);
    assert_eq!(
        ids[0],
        identify("foo"),
        "the first column is identify(label)"
    );
    assert_eq!(ids[1], (identify("foo") << 1) % ((1 << 30) - 1));
    assert_eq!(ids[2], (identify("foo") << 2) % ((1 << 30) - 1));
    assert_eq!(composite_identify("foo", 3), ids, "consistent");
    assert_ne!(composite_identify("bar", 3), ids);
    assert!(composite_identify("foo", 0).is_empty());
}

async fn run(db: &Db, dialect: Dialect) -> Result<()> {
    let pk = match dialect {
        Dialect::Sqlite => "INTEGER PRIMARY KEY AUTOINCREMENT",
        _ => "bigserial PRIMARY KEY",
    };
    raw::execute("DROP TABLE IF EXISTS fxs_things")
        .run()
        .on(db)
        .await?;
    raw::execute(&format!(
        "CREATE TABLE fxs_things (id {pk}, name text NOT NULL)"
    ))
    .run()
    .on(db)
    .await?;
    let fx = Fixtures::new().table::<Thing>(THINGS).unwrap();
    assert_eq!(fx.load().on(db).await?, 2);
    let big = identify("first").max(identify("second"));
    let next = Thing::new()
        .set(Thing::name, "three")
        .create()
        .on(db)
        .await?;
    assert!(
        next.id.into_inner() > big || dialect == Dialect::Sqlite,
        "the next serial id {} is past the fixture ids",
        next.id.into_inner()
    );
    assert_eq!(Thing::count().on(db).await?, 3);
    raw::execute("DROP TABLE fxs_things").run().on(db).await?;
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    run(&db, Dialect::Sqlite).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("fixtures_sequences: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    run(&db, Dialect::Postgres).await
}
