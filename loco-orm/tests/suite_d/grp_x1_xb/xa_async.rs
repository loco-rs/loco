//! Unit XA (D1886): the `*_async` family gives the same value as the sync form, reports a failure
//! when the handle is read (not when it is started), and reads once however often it is read.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::common;
use super::scratch;

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{Db, Dialect, Error};

#[model(table_name = "xa_async_posts")]
pub struct Item {
    pub id: Id<Item>,
    pub views: i64,
    pub name: String,
}

#[tokio::test]
async fn async_forms_equal_sync_forms_and_fail_at_read_time() {
    for db in common::dbs("xa_async").await {
        raw::execute("DROP TABLE IF EXISTS xa_async_posts")
            .run()
            .on(&db)
            .await
            .unwrap();
        let id = if db.dialect() == Dialect::Postgres {
            "id bigserial PRIMARY KEY"
        } else {
            "id INTEGER PRIMARY KEY AUTOINCREMENT"
        };
        raw::execute(&format!(
            "CREATE TABLE xa_async_posts ({id}, views bigint NOT NULL, name varchar(10) NOT NULL)"
        ))
        .run()
        .on(&db)
        .await
        .unwrap();
        for (v, n) in [(10, "a"), (20, "b"), (30, "c")] {
            Item::new()
                .set(Item::views, v)
                .set(Item::name, n)
                .create()
                .on(&db)
                .await
                .unwrap();
        }

        assert_eq!(
            Item::query()
                .count_async()
                .on(&db)
                .await
                .unwrap()
                .wait()
                .await
                .unwrap(),
            3
        );
        assert_eq!(
            Item::query()
                .sum_async(Item::views)
                .on(&db)
                .await
                .unwrap()
                .wait()
                .await
                .unwrap(),
            Item::query().sum(Item::views).on(&db).await.unwrap()
        );
        assert_eq!(
            Item::query()
                .minimum_async(Item::views)
                .on(&db)
                .await
                .unwrap()
                .wait()
                .await
                .unwrap(),
            Some(10)
        );
        assert_eq!(
            Item::query()
                .maximum_async(Item::views)
                .on(&db)
                .await
                .unwrap()
                .wait()
                .await
                .unwrap(),
            Some(30)
        );
        assert_eq!(
            Item::query()
                .average_async(Item::views)
                .on(&db)
                .await
                .unwrap()
                .wait()
                .await
                .unwrap(),
            Some(20.0)
        );
        assert_eq!(
            Item::query()
                .ids_async()
                .on(&db)
                .await
                .unwrap()
                .wait()
                .await
                .unwrap()
                .len(),
            3
        );

        // One handle read twice is one statement.
        let mut h = Item::query()
            .order(Item::id)
            .load_async()
            .on(&db)
            .await
            .unwrap();
        let a = h.get().await.unwrap().len();
        let b = h.get().await.unwrap().len();
        assert_eq!((a, b), (3, 3));

        // The failure shows when the handle is read, not when it is started.
        raw::execute("DROP TABLE xa_async_posts")
            .run()
            .on(&db)
            .await
            .unwrap();
        let broken = Item::query().count_async().on(&db).await.unwrap();
        assert!(broken.wait().await.is_err());
    }
}

/// Rails `select(.., async: true)` inside `transaction do` raises
/// `AsynchronousQueryInsideTransactionError` ("Asynchronous queries are not allowed inside
/// transactions", `database_statements.rb:701`) when the pool runs queries concurrently; `load_async`
/// runs in the foreground there (`relation.rb:1171`). An in-memory SQLite pool is not async-enabled
/// (the Rails test is `unless in_memory_db?`), and a non-joinable (fixture) transaction is allowed.
#[tokio::test]
async fn async_aggregates_in_a_joinable_transaction_raise_rails_error() {
    let path = scratch::path(format!("xa_async_tx_{}.db", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let mut dbs = vec![Db::connect(&format!("sqlite:{}?mode=rwc", path.display()))
        .await
        .unwrap()];
    dbs.extend(common::pg("xa_async_tx").await);
    for db in dbs {
        raw::execute("DROP TABLE IF EXISTS xa_async_posts")
            .run()
            .on(&db)
            .await
            .unwrap();
        let id = if db.dialect() == Dialect::Postgres {
            "id bigserial PRIMARY KEY"
        } else {
            "id INTEGER PRIMARY KEY AUTOINCREMENT"
        };
        raw::execute(&format!(
            "CREATE TABLE xa_async_posts ({id}, views bigint NOT NULL, name varchar(10) NOT NULL)"
        ))
        .run()
        .on(&db)
        .await
        .unwrap();
        Item::new()
            .set(Item::views, 10)
            .set(Item::name, "a")
            .create()
            .on(&db)
            .await
            .unwrap();

        db.transaction(async |tx| {
            let is = |e: Error| matches!(e, Error::AsynchronousQueryInsideTransaction);
            assert!(is(Item::query().count_async().on(tx).await.err().unwrap()));
            assert!(is(Item::query().exists_async().on(tx).await.err().unwrap()));
            assert!(is(Item::query()
                .sum_async(Item::views)
                .on(tx)
                .await
                .err()
                .unwrap()));
            assert!(is(Item::query()
                .minimum_async(Item::views)
                .on(tx)
                .await
                .err()
                .unwrap()));
            assert!(is(Item::query()
                .maximum_async(Item::views)
                .on(tx)
                .await
                .err()
                .unwrap()));
            assert!(is(Item::query()
                .average_async(Item::views)
                .on(tx)
                .await
                .err()
                .unwrap()));
            assert!(is(Item::query().ids_async().on(tx).await.err().unwrap()));
            assert!(is(Item::query()
                .select(Item::name)
                .load_async()
                .on(tx)
                .await
                .err()
                .unwrap()));
            assert!(is(Item::query()
                .select(Item::name)
                .first_async()
                .on(tx)
                .await
                .err()
                .unwrap()));
            assert_eq!(
                Error::AsynchronousQueryInsideTransaction.to_string(),
                "Asynchronous queries are not allowed inside transactions"
            );
            // `load_async` runs in the foreground.
            let mut rows = Item::query().load_async().on(tx).await.unwrap();
            assert_eq!(rows.get().await?.len(), 1);
            Ok::<_, Error>(())
        })
        .await
        .unwrap();

        // Outside a transaction it still starts.
        assert_eq!(
            Item::query()
                .count_async()
                .on(&db)
                .await
                .unwrap()
                .wait()
                .await
                .unwrap(),
            1
        );
    }
    let _ = std::fs::remove_file(&path);
}

#[model(table_name = "xa_async_loose", primary_key = none)]
pub struct Loose {
    pub name: String,
}

/// Rails `reverse_order` with no order, no `implicit_order_column` and no key raises
/// `IrreversibleOrderError` (`query_methods.rb:2047`); with a key (or an implicit order) it reverses that.
#[tokio::test]
async fn reverse_order_with_nothing_to_reverse_is_irreversible() {
    let db = common::sqlite().await;
    raw::execute("CREATE TABLE xa_async_loose (name varchar(10) NOT NULL)")
        .run()
        .on(&db)
        .await
        .unwrap();
    let err = Loose::query()
        .reverse_order()
        .all()
        .on(&db)
        .await
        .unwrap_err();
    assert!(matches!(err, Error::IrreversibleOrder { model: "Loose" }));
    assert!(err
        .to_string()
        .starts_with("Relation has no order values, and Loose has no order columns"));
    // With an order it reverses, key or not.
    assert!(Loose::query()
        .order(Loose::name)
        .reverse_order()
        .all()
        .on(&db)
        .await
        .unwrap()
        .is_empty());
}
