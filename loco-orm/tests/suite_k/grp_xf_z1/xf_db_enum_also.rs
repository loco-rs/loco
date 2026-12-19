//! `#[also("Legacy")]` on a `#[db_enum]` variant: another stored text that reads as the variant and is never written (Rails'
//! `find_sti_class` override mapping a stored name to a class; XF, D1872, corpus app `sti`). SQLite always; Postgres when
//! `ORM_PG_URL` is set.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[db_enum]
pub enum Kind {
    #[stored("Car")]
    #[also("Legacy")]
    #[also("Auto")]
    Car,
    #[stored("Lorry")]
    Truck,
}

#[model(table_name = "xfa_vehicles", sti(column = kind))]
pub struct Vehicle {
    pub id: Id<Vehicle>,
    pub kind: Option<Kind>,
    pub name: String,
}

#[model(table_name = "xfa_vehicles", sti(column = kind, kinds = [Kind::Car]))]
pub struct Car {
    pub id: Id<Car>,
    pub kind: Kind,
    pub name: String,
}

const SQLITE_DDL: [&str; 1] =
    ["CREATE TABLE xfa_vehicles (id INTEGER PRIMARY KEY AUTOINCREMENT, kind TEXT, name TEXT NOT NULL)"];
const POSTGRES_DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS xfa_vehicles",
    "CREATE TABLE xfa_vehicles (id bigserial PRIMARY KEY, kind text, name text NOT NULL)",
];

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    assert_eq!(
        <Kind as loco_orm::__private::DbEnum>::from_db("Legacy"),
        Some(Kind::Car)
    );
    assert_eq!(
        <Kind as loco_orm::__private::DbEnum>::from_db("Auto"),
        Some(Kind::Car)
    );
    assert_eq!(
        <Kind as loco_orm::__private::DbEnum>::from_db("Lorry"),
        Some(Kind::Truck)
    );
    assert_eq!(<Kind as loco_orm::__private::DbEnum>::from_db("Boat"), None);
    // Written as the primary text, read from any of them.
    raw::execute(
        "INSERT INTO xfa_vehicles (kind, name) VALUES ('Legacy', 'old'), ('Auto', 'older')",
    )
    .run()
    .on(db)
    .await?;
    let made = Vehicle::new()
        .set(Vehicle::kind, Some(Kind::Car))
        .set(Vehicle::name, "new")
        .create()
        .on(db)
        .await?;
    assert_eq!(
        loco_orm::__private::DbEnum::as_db(&made.kind.unwrap()),
        "Car"
    );
    let rows = Vehicle::query().order(Vehicle::id).all().on(db).await?;
    assert_eq!(
        rows.iter().map(|v| v.kind).collect::<Vec<_>>(),
        [Some(Kind::Car); 3]
    );
    // A subtype query filters on the primary text only, as Rails' `type IN (sti_name, ..)` does.
    assert_eq!(Car::query().count().on(db).await?, 1);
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
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await
}
