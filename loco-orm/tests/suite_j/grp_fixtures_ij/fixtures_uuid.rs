//! `FixtureSet.identify(label, :uuid)`: a fixture in a table with a uuid primary key gets the
//! label's version-5 uuid, and a label reference into it writes the same uuid (D651).
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::fixtures::{identify_uuid, Fixtures};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

#[model(table_name = "fxu_owners")]
pub struct Owner {
    pub id: Uuid,
    pub name: String,
}

#[model(table_name = "fxu_pets")]
#[belongs_to(owner: Owner)]
pub struct Pet {
    pub id: Uuid,
    pub owner_id: Uuid,
    pub name: String,
}

async fn every_check(db: &Db, dialect: Dialect) -> Result<()> {
    let (uuid, text) = match dialect {
        Dialect::Sqlite => ("BLOB", "TEXT"),
        _ => ("uuid", "text"),
    };
    for t in ["fxu_pets", "fxu_owners"] {
        raw::execute(&format!("DROP TABLE IF EXISTS {t}"))
            .run()
            .on(db)
            .await?;
    }
    raw::execute(&format!(
        "CREATE TABLE fxu_owners (id {uuid} PRIMARY KEY, name {text} NOT NULL)"
    ))
    .run()
    .on(db)
    .await?;
    raw::execute(&format!(
        "CREATE TABLE fxu_pets (id {uuid} PRIMARY KEY, owner_id {uuid} NOT NULL, name {text} NOT NULL)"
    ))
    .run().on(db)
    .await?;
    let fx = Fixtures::new()
        .table::<Owner>("daddy:\n  name: Daddy\nsonny:\n  name: Sonny\n")?
        .table::<Pet>("rex:\n  owner: daddy\n  name: Rex\n")?
        .refer(Pet::owner);
    let tx = db.begin().await?;
    assert_eq!(fx.load().on(&tx).await?, 3);
    let owners = Owner::query().all().on(&tx).await?;
    let daddy = owners
        .iter()
        .find(|o| o.id == identify_uuid("daddy"))
        .unwrap();
    assert_eq!(daddy.name, "Daddy");
    let rex = Pet::query().all().on(&tx).await?.pop().unwrap();
    assert_eq!(rex.owner_id, identify_uuid("daddy"));
    assert_ne!(rex.owner_id, identify_uuid("sonny"));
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
