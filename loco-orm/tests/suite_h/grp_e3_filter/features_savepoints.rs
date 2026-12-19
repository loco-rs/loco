//! Feature `savepoints` (KPI 7): transactions nest as savepoints. An inner block that
//! fails undoes only itself, an inner block that succeeds is kept until the outer
//! transaction ends, a named savepoint can be rolled back to and reused. Runs on SQLite
//! always and PostgreSQL when `ORM_PG_URL` is set. Guide: `basics.md` §10.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "fsp_notes")]
pub struct Note {
    pub id: Id<Note>,
    pub body: String,
}

const SQLITE_DDL: [&str; 1] =
    ["CREATE TABLE fsp_notes (id INTEGER PRIMARY KEY AUTOINCREMENT, body TEXT NOT NULL)"];
const POSTGRES_DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS fsp_notes",
    "CREATE TABLE fsp_notes (id bigserial PRIMARY KEY, body text NOT NULL)",
];

async fn bodies(db: &Db) -> Result<Vec<String>> {
    Note::query()
        .order(Note::id)
        .select(Note::body)
        .all()
        .on(db)
        .await
}

async fn note(body: &str, db: &impl Writes<Note>) -> Result<()> {
    Note::new().set(Note::body, body).create().on(db).await?;
    Ok(())
}

async fn every_check(db: &Db) -> Result<()> {
    // An inner failure undoes the inner writes only; an inner success stays.
    db.transaction(async |tx| -> Result<()> {
        note("outer", tx).await?;
        let failed: Result<()> = tx
            .transaction(async |sp| -> Result<()> {
                note("inner-lost", sp).await?;
                // One level deeper: this one succeeds, but its parent fails.
                sp.transaction(async |deep| -> Result<()> { note("deep-lost", deep).await })
                    .await?;
                Err(Error::aborted::<Note>(Op::Create))
            })
            .await;
        assert!(failed.is_err());
        tx.transaction(async |sp| -> Result<()> { note("inner-kept", sp).await })
            .await?;
        Ok(())
    })
    .await?;
    assert_eq!(bodies(db).await?, ["outer", "inner-kept"]);

    // A released savepoint is not final: the outer transaction can still undo it.
    let undone: Result<()> = db
        .transaction(async |tx| -> Result<()> {
            tx.transaction(async |sp| -> Result<()> { note("released", sp).await })
                .await?;
            Err(Error::aborted::<Note>(Op::Create))
        })
        .await;
    assert!(undone.is_err());
    assert_eq!(bodies(db).await?, ["outer", "inner-kept"]);

    // A named savepoint: roll back to it, keep it open, write again, release it.
    db.transaction(async |tx| -> Result<()> {
        note("before", tx).await?;
        let sp = tx.savepoint("first").await?;
        note("tried", &sp).await?;
        sp.rollback_to().await?;
        note("retried", &sp).await?;
        sp.release().await?;
        Ok(())
    })
    .await?;
    assert_eq!(
        bodies(db).await?,
        ["outer", "inner-kept", "before", "retried"]
    );
    Ok(())
}

#[tokio::test]
async fn savepoints_nest_and_roll_back_independently() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    for statement in SQLITE_DDL {
        raw::execute(statement).run().on(&db).await?;
    }
    every_check(&db).await?;
    if let Ok(url) = crate::common::pg_test_url() {
        let db = Db::connect(&url).await?;
        for statement in POSTGRES_DDL {
            raw::execute(statement).run().on(&db).await?;
        }
        every_check(&db).await?;
        raw::execute("DROP TABLE fsp_notes").run().on(&db).await?;
    }
    Ok(())
}
