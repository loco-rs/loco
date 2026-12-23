//! `Db::pinned`: one connection inside a transaction that is never committed, shared by every
//! clone of the handle (Rails' transactional tests). SQLite on a file, then PostgreSQL when
//! `ORM_PG_URL` is set.

use super::{common, scratch};
use std::time::Duration;

use loco_orm::prelude::*;
use loco_orm::{raw, Dialect};

#[model(table_name = "pin_rows")]
pub struct PinRow {
    pub id: Id<PinRow>,
    pub title: String,
}

async fn schema(db: &Db) -> Result<()> {
    let pk = match db.dialect() {
        Dialect::Sqlite => "INTEGER PRIMARY KEY AUTOINCREMENT",
        _ => "bigserial PRIMARY KEY",
    };
    raw::execute("DROP TABLE IF EXISTS pin_rows")
        .run()
        .on(db)
        .await?;
    raw::execute(&format!(
        "CREATE TABLE pin_rows (id {pk}, title TEXT NOT NULL)"
    ))
    .run()
    .on(db)
    .await?;
    Ok(())
}

async fn add(db: &Db, title: &str) -> Result<PinRow> {
    PinRow::new()
        .set(PinRow::title, title)
        .create()
        .on(db)
        .await
}

async fn count(db: &Db) -> Result<i64> {
    PinRow::query().count().on(db).await
}

/// The rows the pool sees once the pinned transaction is gone: its rollback runs when the
/// last handle drops, so wait for it briefly.
async fn settled(db: &Db, want: i64) -> Result<()> {
    for _ in 0..100 {
        if count(db).await? == want {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(count(db).await?, want, "the pinned writes were rolled back");
    Ok(())
}

async fn run(db: &Db) -> Result<()> {
    schema(db).await?;
    add(db, "kept").await?;
    assert!(!db.is_pinned());
    assert!(db.savepoint("nope").await.is_err(), "no pin, no savepoint");

    let pinned = db.pinned().await?;
    assert!(pinned.is_pinned());
    assert!(!db.is_pinned(), "the handle it came from is not pinned");
    add(&pinned, "a").await?;
    assert_eq!(
        count(&pinned).await?,
        2,
        "a pinned handle reads its own writes"
    );

    // Clones, a second pin, a scope and another task all run on the one connection.
    let clone = pinned.clone();
    add(&clone, "b").await?;
    let again = pinned.pinned().await?;
    add(&again, "c").await?;
    pinned
        .scope(async { PinRow::new().set(PinRow::title, "d").create().await })
        .await?;
    let other = pinned.clone();
    tokio::spawn(async move { add(&other, "e").await })
        .await
        .expect("the task ran")?;
    assert_eq!(count(&pinned).await?, 6);

    // A transaction on it is a savepoint: a failed one undoes only its own writes.
    let failed: Result<()> = pinned
        .transaction(async |tx| {
            PinRow::new()
                .set(PinRow::title, "x")
                .create()
                .on(tx)
                .await?;
            Err(Error::Configuration("undo".into()))
        })
        .await;
    assert!(failed.is_err());
    assert_eq!(count(&pinned).await?, 6, "the failed block's row is gone");
    pinned
        .transaction(async |tx| {
            PinRow::new()
                .set(PinRow::title, "f")
                .create()
                .on(tx)
                .await?;
            Ok::<_, Error>(())
        })
        .await?;
    assert_eq!(count(&pinned).await?, 7, "a committed block's row stays");

    // A named savepoint.
    {
        let sp = pinned.savepoint("before_g").await?;
        add(&pinned, "g").await?;
        assert_eq!(count(&pinned).await?, 8);
        sp.rollback_to().await?;
        assert_eq!(count(&pinned).await?, 7);
        sp.release().await?;
    }

    // Dropping every handle rolls everything back.
    drop((pinned, clone, again));
    settled(db, 1).await?;

    // `unpin` rolls back at once; the handle does not fall back to the pool.
    let pinned = db.pinned().await?;
    add(&pinned, "h").await?;
    assert!(pinned.unpin().await?);
    assert!(!pinned.is_pinned());
    assert_eq!(count(db).await?, 1);
    assert!(add(&pinned, "late").await.is_err());
    assert_eq!(count(db).await?, 1);
    assert!(pinned.unpin().await.is_err(), "nothing left to unpin");
    Ok(())
}

#[tokio::test]
async fn st_pinned_db() -> Result<()> {
    let path = scratch::path(format!("st_pinned_db_{}.db", std::process::id()));
    let url = format!("sqlite://{}?mode=rwc", path.to_path_buf().display());
    let db = Db::connect(&url).await?;
    run(&db).await?;
    if let Some(db) = common::pg("st_pinned_db").await {
        run(&db).await?;
    }
    Ok(())
}
