//! Unit IN (D770): `TxOptions::joinable(false)` and `is_joinable()`, Rails
//! `with_lock(requires_new: true, joinable: false)` and `current_transaction.joinable?`.
//! SQLite always, PostgreSQL when `ORM_PG_URL` is set. `docs/guide/querying.md` (Transactions).

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::{raw, TxOptions};

#[model(table_name = "in_jn_items")]
pub struct Item {
    pub id: Id<Item>,
    pub name: String,
}

const SQLITE_DDL: [&str; 1] =
    ["CREATE TABLE in_jn_items (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)"];
const POSTGRES_DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS in_jn_items",
    "CREATE TABLE in_jn_items (id bigserial PRIMARY KEY, name text NOT NULL)",
];

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for s in ddl {
        raw::execute(s).run().on(db).await?;
    }
    let item = Item::new().set(Item::name, "a").create().on(db).await?;

    // A plain transaction and block are joinable.
    db.transaction(async |tx| {
        assert!(tx.is_joinable());
        tx.transaction(async |sp| {
            assert!(sp.is_joinable());
            Ok::<_, Error>(())
        })
        .await
    })
    .await?;

    // `joinable(false)` on a transaction, a block, and a locking block.
    db.transaction_with(TxOptions::new().joinable(false), async |tx| {
        assert!(!tx.is_joinable());
        Ok::<_, Error>(())
    })
    .await?;
    db.transaction(async |tx| {
        tx.transaction_with(TxOptions::new().joinable(false), async |sp| {
            assert!(!sp.is_joinable());
            sp.transaction(async |inner| {
                assert!(inner.is_joinable());
                Ok::<_, Error>(())
            })
            .await
        })
        .await?;
        let seen = tx
            .with_lock(
                &item,
                TxOptions::new().joinable(false),
                async |sp, locked| {
                    assert_eq!(locked.name, "a");
                    Ok::<_, Error>(sp.is_joinable())
                },
            )
            .await?;
        assert!(!seen);
        // The locking block is its own savepoint: its error rolls only it back.
        let failed: Result<(), Error> = tx
            .with_lock(&item, TxOptions::new(), async |sp, locked| {
                locked.change().set(Item::name, "b").update().on(sp).await?;
                Err(Error::not_found("boom"))
            })
            .await;
        failed.unwrap_err();
        assert_eq!(Item::find(item.id).on(tx).await?.name, "a");
        Ok::<_, Error>(())
    })
    .await
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("in_joinable: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    raw::execute("DROP TABLE in_jn_items").run().on(&db).await?;
    Ok(())
}
