//! D901: refusing a delete under `ON DELETE RESTRICT` is a `ForeignKeyViolation` on both
//! dialects. SQLite reports it with the constraint-trigger code (1811), which the driver
//! once left as `Error::Database`. Postgres runs when `ORM_PG_URL` is set.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

async fn check(db: &Db, dialect: Dialect) -> Result<()> {
    let serial = match dialect {
        Dialect::Sqlite => "INTEGER PRIMARY KEY AUTOINCREMENT",
        _ => "bigserial PRIMARY KEY",
    };
    raw::execute("DROP TABLE IF EXISTS cm_fk_parents")
        .run()
        .on(db)
        .await?;
    raw::execute(&format!("CREATE TABLE cm_fk_parents (id {serial}, parent_id bigint REFERENCES cm_fk_parents(id) ON DELETE RESTRICT)"))
        .run().on(db)
        .await?;
    raw::execute("INSERT INTO cm_fk_parents (id, parent_id) VALUES (1, NULL)")
        .run()
        .on(db)
        .await?;
    raw::execute("INSERT INTO cm_fk_parents (id, parent_id) VALUES (2, 1)")
        .run()
        .on(db)
        .await?;
    let err = raw::execute("DELETE FROM cm_fk_parents WHERE id = 1")
        .run()
        .on(db)
        .await
        .unwrap_err();
    assert!(matches!(err, Error::ForeignKeyViolation(_)), "{err:?}");
    assert_eq!(err.label(), "foreign_key_violation");
    raw::execute("DELETE FROM cm_fk_parents WHERE id = 2")
        .run()
        .on(db)
        .await?;
    raw::execute("DROP TABLE cm_fk_parents")
        .run()
        .on(db)
        .await?;
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    check(&db, Dialect::Sqlite).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("cm_fk_restrict: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    check(&db, Dialect::Postgres).await
}
