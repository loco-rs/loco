//! `Query::create_with_nested` (unit CW, D495): `Parent.create_with(children_attributes: [..])`
//! saves the children with the scoped create, and `find_or_create_by` creates nothing on a hit.
//! SQLite always; Postgres when `ORM_PG_URL` is set. `docs/guide/querying.md` §158 is
//! `guide_create_with_nested`.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "cwn_crews", params)]
#[has_many(sailors: Sailor, foreign_key = crew_id, nested)]
pub struct Crew {
    pub id: Id<Crew>,
    pub name: Option<String>,
}

#[model(table_name = "cwn_sailors", params)]
pub struct Sailor {
    pub id: Id<Sailor>,
    pub name: Option<String>,
    pub crew_id: Option<Id<Crew>>,
}

const SQLITE_DDL: [&str; 2] = [
    "CREATE TABLE cwn_crews (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT)",
    "CREATE TABLE cwn_sailors (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT, crew_id INTEGER)",
];
const POSTGRES_DDL: [&str; 4] = [
    "DROP TABLE IF EXISTS cwn_sailors",
    "DROP TABLE IF EXISTS cwn_crews",
    "CREATE TABLE cwn_crews (id bigserial PRIMARY KEY, name text)",
    "CREATE TABLE cwn_sailors (id bigserial PRIMARY KEY, name text, crew_id bigint)",
];

/// `Crew.where(name: "Red").create_with(sailors_attributes: [{ name: "Ann" }]).create!`.
async fn guide_create_with_nested(db: &Db) -> Result<()> {
    let params = vec![SailorParams::new().name("Ann")];
    let crew = Crew::query()
        .filter(Crew::name.eq("Red"))
        .create_with_nested(Crew::sailors, params)
        .create(Crew::new(), db)
        .await?;
    assert_eq!(crew.name.as_deref(), Some("Red"));
    assert_eq!(Sailor::query().count().on(db).await?, 1);
    Ok(())
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    guide_create_with_nested(db).await?;
    // `find_or_create_by`: a miss creates the parent and its children, a hit creates nothing.
    for expected in [2, 2] {
        let (_, _) = Crew::query()
            .create_with_nested(Crew::sailors, vec![SailorParams::new().name("Bo")])
            .find_or_create_by(
                Crew::name.eq("Blue"),
                Crew::new().set(Crew::name, "Blue"),
                db,
            )
            .await?;
        assert_eq!(Sailor::query().count().on(db).await?, expected);
    }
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
        eprintln!("cw_create_with_nested: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    raw::execute("DROP TABLE cwn_sailors").run().on(&db).await?;
    raw::execute("DROP TABLE cwn_crews").run().on(&db).await?;
    Ok(())
}
