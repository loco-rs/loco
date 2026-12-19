//! `Query::join_lateral` / `left_join_lateral` (unit CW, D562): `JOIN LATERAL (select) AS alias`.
//! SQLite always (it rejects the statement); Postgres when `ORM_PG_URL` is set.
//! `docs/guide/querying.md` §167 is `guide_lateral`.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "cwl_owners")]
pub struct Owner {
    pub id: Id<Owner>,
    pub name: String,
}

/// The alias of the lateral select; no table of this name exists.
#[model(table_name = "bar", primary_key = none)]
pub struct Bar {
    pub id: Id<Owner>,
}

const SQLITE_DDL: [&str; 1] =
    ["CREATE TABLE cwl_owners (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)"];
const POSTGRES_DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS cwl_owners",
    "CREATE TABLE cwl_owners (id bigserial PRIMARY KEY, name text NOT NULL)",
];

/// `users.joins("JOIN LATERAL (SELECT ..) bar ON ..")`, typed.
async fn guide_lateral(db: &Db) -> Result<Vec<String>> {
    let sub = Owner::filter(Owner::name.like("a%")).select(Owner::id);
    Owner::query()
        .join_lateral::<Bar, _, _, _>(sub, Bar::id.eq(Owner::id))
        .order(Owner::id.asc())
        .select(Owner::name)
        .all()
        .on(db)
        .await
}

async fn every_check_postgres(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    for name in ["alice", "bob", "avery"] {
        raw::execute(&format!("INSERT INTO cwl_owners (name) VALUES ('{name}')"))
            .run()
            .on(db)
            .await?;
    }
    assert_eq!(guide_lateral(db).await?, ["alice", "avery"]);
    // The left form keeps the owners the lateral select does not match.
    let sub = Owner::filter(Owner::name.like("a%")).select(Owner::id);
    let all = Owner::query()
        .left_join_lateral::<Bar, _, _, _>(sub, Bar::id.eq(Owner::id))
        .order(Owner::id.asc())
        .select(Owner::name)
        .all()
        .on(db)
        .await?;
    assert_eq!(all, ["alice", "bob", "avery"]);
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    for statement in SQLITE_DDL {
        raw::execute(statement).run().on(&db).await?;
    }
    // The statement is the Rails text; SQLite has no LATERAL and says so.
    assert!(guide_lateral(&db).await.is_err(), "SQLite has no LATERAL");
    Ok(())
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("cw_lateral: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check_postgres(&db, &POSTGRES_DDL).await?;
    raw::execute("DROP TABLE cwl_owners").run().on(&db).await?;
    Ok(())
}
