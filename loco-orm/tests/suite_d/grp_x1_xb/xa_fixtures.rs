//! Unit XA (D1878): fixtures as Rails reads and loads them. `DEFAULTS` is ignored as a row and only
//! merges through `<<: *DEFAULTS`; `_fixture: ignore: base` takes one label; a file may load before the
//! rows it references (referential integrity is off for the load), then the keys are checked.
//! SQLite always, PostgreSQL when `ORM_PG_URL` is set.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::common;

use loco_orm::fixtures::{identify, Fixtures};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

#[model(table_name = "xa_owners")]
pub struct Owner {
    pub id: Id<Owner>,
    pub name: String,
    pub active: bool,
}

#[model(table_name = "xa_things")]
#[belongs_to(owner: Owner)]
pub struct Thing {
    pub id: Id<Thing>,
    pub owner_id: Id<Owner>,
    pub title: String,
}

async fn setup(db: &Db) {
    raw::execute("DROP TABLE IF EXISTS xa_things")
        .run()
        .on(db)
        .await
        .unwrap();
    raw::execute("DROP TABLE IF EXISTS xa_owners")
        .run()
        .on(db)
        .await
        .unwrap();
    let id = if db.dialect() == Dialect::Postgres {
        "id bigserial PRIMARY KEY"
    } else {
        "id INTEGER PRIMARY KEY AUTOINCREMENT"
    };
    raw::execute(&format!("CREATE TABLE xa_owners ({id}, name varchar(20) NOT NULL, active boolean NOT NULL DEFAULT false)"))
        .run().on(db)
        .await
        .unwrap();
    raw::execute(&format!(
        "CREATE TABLE xa_things ({id}, owner_id bigint NOT NULL REFERENCES xa_owners(id), title varchar(20) NOT NULL)"
    ))
    .run().on(db)
    .await
    .unwrap();
}

const OWNERS: &str = "
_fixture:
  ignore: base
DEFAULTS: &DEFAULTS
  active: true
base:
  name: Base
plain:
  name: Plain
merged:
  <<: *DEFAULTS
  name: Merged
";

const THINGS: &str = "one:\n  title: One\n  owner: merged\n";

#[tokio::test]
async fn defaults_merge_only_through_the_anchor_and_a_file_may_come_first() {
    for db in common::dbs("xa_fixtures").await {
        setup(&db).await;
        // The things come first: their owner is written after them, inside the same load.
        let fx = Fixtures::new()
            .table::<Thing>(THINGS)
            .unwrap()
            .table::<Owner>(OWNERS)
            .unwrap()
            .refer(Thing::owner);
        assert_eq!(
            fx.labels::<Owner>(),
            ["plain", "merged"],
            "`ignore: base` takes one label, DEFAULTS is no row"
        );
        let tx = db.begin().await.unwrap();
        fx.clear().on(&tx).await.unwrap();
        fx.load().on(&tx).await.unwrap();
        tx.commit().await.unwrap();
        let plain: Owner = fx.get("plain").on(&db).await.unwrap();
        let merged: Owner = fx.get("merged").on(&db).await.unwrap();
        assert!(
            !plain.active,
            "a row does not take DEFAULTS without `<<: *DEFAULTS`"
        );
        assert!(merged.active);
        let thing = Thing::query().sole().on(&db).await.unwrap();
        assert_eq!(thing.owner_id.into_inner(), identify("merged"));
    }
}
