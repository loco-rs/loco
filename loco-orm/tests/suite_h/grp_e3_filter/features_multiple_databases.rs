//! Feature `multiple_databases` (KPI 7): every call names its database, so two `Db`
//! handles hold two databases with the same model in each, and neither sees the
//! other's rows or transactions. Guide: `basics.md` §14.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::scratch;
use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "fmd_notes")]
pub struct Note {
    pub id: Id<Note>,
    pub body: String,
}

async fn bodies(db: &Db) -> Result<Vec<String>> {
    Note::query()
        .order(Note::id)
        .select(Note::body)
        .all()
        .on(db)
        .await
}

async fn every_check(a: &Db, b: &Db) -> Result<()> {
    Note::new().set(Note::body, "in a").create().on(a).await?;
    assert_eq!(bodies(a).await?, ["in a"]);
    assert!(bodies(b).await?.is_empty());

    // A model read from one database is written to the other by naming it.
    let moved = Note::find_by(Note::body.eq("in a")).on(a).await?.unwrap();
    Note::new()
        .set(Note::body, moved.body.clone())
        .create()
        .on(b)
        .await?;
    assert_eq!(bodies(b).await?, ["in a"]);

    // Transactions are per database: commit one, roll the other back.
    a.transaction(async |tx| -> Result<()> {
        Note::new()
            .set(Note::body, "a committed")
            .create()
            .on(tx)
            .await?;
        Ok(())
    })
    .await?;
    let undone: Result<()> = b
        .transaction(async |tx| -> Result<()> {
            Note::new()
                .set(Note::body, "b undone")
                .create()
                .on(tx)
                .await?;
            Err(Error::aborted::<Note>(Op::Create))
        })
        .await;
    assert!(undone.is_err());
    assert_eq!(bodies(a).await?, ["in a", "a committed"]);
    assert_eq!(bodies(b).await?, ["in a"]);

    // A bulk write on one database does not touch the other.
    assert_eq!(
        Note::filter(Note::body.eq("in a"))
            .delete_all()
            .on(a)
            .await?,
        1
    );
    assert_eq!(Note::count().on(a).await?, 1);
    assert_eq!(Note::count().on(b).await?, 1);
    Ok(())
}

#[tokio::test]
async fn two_databases_stay_apart() -> Result<()> {
    let pid = std::process::id();
    let paths = ["a", "b"].map(|n| scratch::path(format!("loco-orm-fmd-{n}-{pid}.db")));
    for p in &paths {
        let _ = std::fs::remove_file(p);
    }
    let a = Db::connect(&format!("sqlite://{}", paths[0].display())).await?;
    let b = Db::connect(&format!("sqlite://{}", paths[1].display())).await?;
    for db in [&a, &b] {
        raw::execute(
            "CREATE TABLE fmd_notes (id INTEGER PRIMARY KEY AUTOINCREMENT, body TEXT NOT NULL)",
        )
        .run()
        .on(db)
        .await?;
    }
    let result = every_check(&a, &b).await;
    a.close().await;
    b.close().await;
    for p in &paths {
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", p.display()));
        }
    }
    result?;

    if let Ok(url) = crate::common::pg_server_url() {
        // Two PostgreSQL databases would do; two schemas on separate pools behave the same.
        let joiner = if url.contains('?') { '&' } else { '?' };
        let a = Db::connect(&url).await?;
        raw::execute("DROP SCHEMA IF EXISTS fmd_b CASCADE")
            .run()
            .on(&a)
            .await?;
        raw::execute("CREATE SCHEMA fmd_b").run().on(&a).await?;
        let b = Db::connect(&format!("{url}{joiner}options=-c%20search_path%3Dfmd_b")).await?;
        raw::execute("DROP TABLE IF EXISTS fmd_notes")
            .run()
            .on(&a)
            .await?;
        for db in [&a, &b] {
            raw::execute("CREATE TABLE fmd_notes (id bigserial PRIMARY KEY, body text NOT NULL)")
                .run()
                .on(db)
                .await?;
        }
        let result = every_check(&a, &b).await;
        raw::execute("DROP TABLE fmd_notes").run().on(&a).await?;
        raw::execute("DROP SCHEMA fmd_b CASCADE")
            .run()
            .on(&a)
            .await?;
        result?;
    }
    Ok(())
}
