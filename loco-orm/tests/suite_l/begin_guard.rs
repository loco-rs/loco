//! While a `db.begin()` guard is open, a statement that does not name it fails and says what to
//! write: it would run on another connection, outside the transaction. Every case runs on a
//! SQLite file (a pool of several connections) and, with `ORM_PG_URL` set, on PostgreSQL.
#![allow(clippy::unwrap_used)]

use std::time::{Duration, Instant};

use crate::{common, scratch};
use loco_orm::prelude::*;
use loco_orm::{raw, Db, Error, TxOptions};

#[model(table_name = "bg_items")]
pub struct BgItem {
    pub id: Id<BgItem>,
    pub n: i64,
}

const MESSAGE: &str = "configuration: a transaction opened with `begin()` is open here, and \
     this statement does not name it: it would run on another connection, outside the \
     transaction. Add `.on(&tx)`, or use `db.transaction(..)`, whose block runs its statements \
     in the transaction. To run it outside on purpose, name the database: `.on(&db)`";

async fn setup(db: &Db) {
    let id = match db.dialect() {
        loco_orm::Dialect::Postgres => "BIGSERIAL PRIMARY KEY",
        _ => "INTEGER PRIMARY KEY",
    };
    for sql in [
        format!("CREATE TABLE bg_items (id {id}, n BIGINT NOT NULL)"),
        "INSERT INTO bg_items (n) VALUES (1)".to_owned(),
    ] {
        raw::execute(&sql).run().on(db).await.unwrap();
    }
}

fn refused<T: std::fmt::Debug>(out: loco_orm::Result<T>) {
    assert_eq!(out.unwrap_err().to_string(), MESSAGE);
}

async fn count(db: &Db) -> i64 {
    BgItem::query().count().on(db).await.unwrap()
}

/// Every kind of statement, and a `transaction(..)` block, is refused at once, and the ones that
/// say where they run are not.
async fn a_statement_that_misses_the_guard_fails(db: Db) {
    setup(&db).await;
    let started = Instant::now();
    Box::pin(db.scope(async {
        let tx = db.begin().await.unwrap();
        refused(BgItem::new().set(BgItem::n, 2).create().await.map(|_| ()));
        refused(BgItem::query().count().await);
        refused(BgItem::query().delete_all().await);
        refused(raw::execute("DELETE FROM bg_items").run().await);
        refused(loco_orm::transaction(async |_| Ok::<_, Error>(())).await);
        BgItem::new()
            .set(BgItem::n, 3)
            .create()
            .on(&tx)
            .await
            .unwrap();
        // A read: on SQLite a second writer would wait for the open transaction.
        assert_eq!(BgItem::query().count().on(&db).await.unwrap(), 1);
        tx.rollback().await.unwrap();
    }))
    .await;
    assert_eq!(count(&db).await, 1);
    assert!(started.elapsed() < Duration::from_secs(4), "it waited");
}

/// Nothing is refused once the guard ended, however it did.
async fn an_ended_guard_refuses_nothing(db: Db) {
    setup(&db).await;
    Box::pin(db.scope(async {
        db.begin().await.unwrap().commit().await.unwrap();
        assert_eq!(BgItem::query().count().await.unwrap(), 1);
        db.begin().await.unwrap().rollback().await.unwrap();
        assert_eq!(BgItem::query().count().await.unwrap(), 1);
        drop(db.begin_with(TxOptions::new()).await.unwrap());
        assert_eq!(BgItem::query().count().await.unwrap(), 1);
        let (first, second) = (
            db.begin().await.unwrap(),
            db.begin_with(TxOptions::new().lazy()).await.unwrap(),
        );
        drop(second);
        refused(BgItem::query().count().await);
        first.commit().await.unwrap();
        BgItem::new().set(BgItem::n, 2).create().await.unwrap();
    }))
    .await;
    assert_eq!(count(&db).await, 2);
}

/// Work that has a scope of its own is not the guard's: another task, a transaction block, a
/// statement's own inner queries. What only asks the scope something is answered.
async fn others_are_not_refused(db: Db) {
    setup(&db).await;
    let other = db.clone();
    Box::pin(db.scope(async {
        // Lazy: on SQLite the block below could not start while another writer is open.
        let tx = db.begin_with(TxOptions::new().lazy()).await.unwrap();
        let task =
            tokio::spawn(async move { other.scope(BgItem::query().count().into_future()).await });
        assert_eq!(task.await.unwrap().unwrap(), 1);
        let inside: loco_orm::Result<i64> = db
            .transaction(async |_| BgItem::query().count().await)
            .await;
        assert_eq!(inside.unwrap(), 1);
        let nested: loco_orm::Result<i64> = tx
            .transaction(async |_| BgItem::query().count().await)
            .await;
        assert_eq!(nested.unwrap(), 1);
        assert!(loco_orm::Current::db().is_some());
        loco_orm::now().unwrap();
        tx.rollback().await.unwrap();
    }))
    .await;
}

/// Inside a transaction block a statement belongs to the block, also while a guard for
/// something else (a record that must outlive the block) is open.
async fn a_block_keeps_its_statements(db: Db) {
    setup(&db).await;
    let out: loco_orm::Result<()> = db
        .transaction(async |_| {
            let apart = db.begin_with(TxOptions::new().lazy()).await?;
            BgItem::new().set(BgItem::n, 2).create().await?;
            apart.rollback().await
        })
        .await;
    out.unwrap();
    assert_eq!(count(&db).await, 2);
}

/// A callback of a statement on the guard runs in the caller's scope, and is refused there.
async fn a_callback_is_refused_too(db: Db) {
    setup(&db).await;
    Box::pin(db.scope(async {
        let tx = db.begin().await.unwrap();
        let out = BgItem::query()
            .find_each(async |item| {
                BgItem::new().set(BgItem::n, item.n).create().await?;
                Ok(())
            })
            .on(&tx)
            .await;
        refused(out);
        tx.rollback().await.unwrap();
    }))
    .await;
    assert_eq!(count(&db).await, 1);
}

/// The same in a test that runs in a pinned transaction.
async fn a_pinned_database_refuses_too(db: Db) {
    setup(&db).await;
    let pinned = db.pinned().await.unwrap();
    Box::pin(pinned.scope(async {
        assert_eq!(BgItem::query().count().await.unwrap(), 1);
        let tx = pinned.begin_with(TxOptions::new().lazy()).await.unwrap();
        refused(BgItem::query().count().await);
        tx.rollback().await.unwrap();
        assert_eq!(BgItem::query().count().await.unwrap(), 1);
    }))
    .await;
}

/// A guard on another database than the one in scope: the statement was never meant for it.
#[tokio::test]
async fn a_guard_on_another_database_is_no_reason() {
    let (a, _pa) = sqlite("other-a").await;
    let (b, _pb) = sqlite("other-b").await;
    setup(&a).await;
    Box::pin(a.scope(async {
        let tx = b.begin().await.unwrap();
        assert_eq!(BgItem::query().count().await.unwrap(), 1);
        tx.rollback().await.unwrap();
    }))
    .await;
}

async fn sqlite(tag: &str) -> (Db, scratch::Scratch) {
    let path = scratch::path(format!("loco-orm-bg-{tag}-{}.db", std::process::id()));
    let db = Db::connect(&format!("sqlite://{}", path.display()))
        .await
        .unwrap();
    (db, path)
}

macro_rules! on_both {
    ($($case:ident, $sqlite:ident, $pg:ident;)*) => {$(
        #[tokio::test]
        async fn $sqlite() {
            let (db, _path) = sqlite(stringify!($case)).await;
            $case(db).await;
        }

        #[tokio::test]
        async fn $pg() {
            let Some(db) = common::pg(stringify!($pg)).await else {
                return;
            };
            $case(db).await;
        }
    )*};
}

on_both! {
    a_statement_that_misses_the_guard_fails, bg_misses_sqlite, bg_misses_pg;
    an_ended_guard_refuses_nothing, bg_ended_sqlite, bg_ended_pg;
    others_are_not_refused, bg_others_sqlite, bg_others_pg;
    a_block_keeps_its_statements, bg_block_sqlite, bg_block_pg;
    a_callback_is_refused_too, bg_callback_sqlite, bg_callback_pg;
    a_pinned_database_refuses_too, bg_pinned_sqlite, bg_pinned_pg;
}
