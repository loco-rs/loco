//! Feature `read_replicas` (KPI 7): `ConnectOptions::replica_url` opens a second pool;
//! `db.replica()` reads from it and cannot write (typed writes need `Primary`), while
//! the `Db` itself reads and writes the primary. Without a replica URL the replica
//! reads the primary. Guide: `basics.md` §14 and §11.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::scratch;
use loco_orm::prelude::*;
use loco_orm::{raw, ConnectOptions};

#[model(table_name = "frr_notes")]
pub struct Note {
    pub id: Id<Note>,
    pub body: String,
}

async fn bodies(db: &impl Executor) -> Result<Vec<String>> {
    Note::query()
        .order(Note::id)
        .select(Note::body)
        .all()
        .on(db)
        .await
}

/// `primary` and `other` are two databases with a `frr_notes` table each.
async fn every_check(primary: &Db, other_url: &str, primary_url: &str) -> Result<()> {
    Note::new()
        .set(Note::body, "primary row")
        .create()
        .on(primary)
        .await?;
    let separate = Db::connect(other_url).await?;
    Note::new()
        .set(Note::body, "replica row")
        .create()
        .on(&separate)
        .await?;
    separate.close().await;

    let db = Db::connect_with(ConnectOptions::new(primary_url).replica_url(other_url)).await?;
    // The Db reads and writes the primary; the replica reads its own database.
    assert_eq!(bodies(&db).await?, ["primary row"]);
    assert_eq!(bodies(&db.replica()).await?, ["replica row"]);
    Note::new()
        .set(Note::body, "written later")
        .create()
        .on(&db)
        .await?;
    assert_eq!(bodies(&db).await?, ["primary row", "written later"]);
    assert_eq!(bodies(&db.replica()).await?, ["replica row"]);
    assert_eq!(Note::count().on(&db.replica()).await?, 1);

    // With no replica URL, `replica()` reads the primary.
    let plain = Db::connect(primary_url).await?;
    assert_eq!(
        bodies(&plain.replica()).await?,
        ["primary row", "written later"]
    );
    db.close().await;
    plain.close().await;
    Ok(())
}

#[tokio::test]
async fn replica_reads_its_own_pool_and_primary_writes() -> Result<()> {
    let pid = std::process::id();
    let paths = ["p", "r"].map(|n| scratch::path(format!("loco-orm-frr-{n}-{pid}.db")));
    for p in &paths {
        let _ = std::fs::remove_file(p);
    }
    let urls = [&paths[0], &paths[1]].map(|p| format!("sqlite://{}", p.display()));
    let primary = Db::connect(&urls[0]).await?;
    for url in &urls {
        let db = Db::connect(url).await?;
        raw::execute("CREATE TABLE IF NOT EXISTS frr_notes (id INTEGER PRIMARY KEY AUTOINCREMENT, body TEXT NOT NULL)")
            .run().on(&db)
            .await?;
        db.close().await;
    }
    let result = every_check(&primary, &urls[1], &urls[0]).await;
    primary.close().await;
    for p in &paths {
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", p.display()));
        }
    }
    result?;

    if let Ok(url) = crate::common::pg_server_url() {
        let joiner = if url.contains('?') { '&' } else { '?' };
        let admin = Db::connect(&url).await?;
        raw::execute("DROP SCHEMA IF EXISTS frr_r CASCADE")
            .run()
            .on(&admin)
            .await?;
        raw::execute("CREATE SCHEMA frr_r").run().on(&admin).await?;
        raw::execute("DROP TABLE IF EXISTS frr_notes")
            .run()
            .on(&admin)
            .await?;
        let replica_url = format!("{url}{joiner}options=-c%20search_path%3Dfrr_r");
        for u in [&url, &replica_url] {
            let db = Db::connect(u).await?;
            raw::execute("CREATE TABLE frr_notes (id bigserial PRIMARY KEY, body text NOT NULL)")
                .run()
                .on(&db)
                .await?;
            db.close().await;
        }
        let result = every_check(&admin, &replica_url, &url).await;
        raw::execute("DROP TABLE frr_notes")
            .run()
            .on(&admin)
            .await?;
        raw::execute("DROP SCHEMA frr_r CASCADE")
            .run()
            .on(&admin)
            .await?;
        result?;
    }
    Ok(())
}
