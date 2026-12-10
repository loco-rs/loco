//! Unit XA (D1886): the `*_async` family gives the same value as the sync form, reports a failure
//! when the handle is read (not when it is started), and reads once however often it is read.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

#[path = "w4_support/common.rs"]
mod common;

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

#[model(table = "xa_async_posts")]
pub struct Item {
    pub id: Id<Item>,
    pub views: i64,
    pub name: String,
}

#[tokio::test]
async fn async_forms_equal_sync_forms_and_fail_at_read_time() {
    for db in common::dbs("xa_async").await {
        raw::execute("DROP TABLE IF EXISTS xa_async_posts").run(&db).await.unwrap();
        let id = if db.dialect() == Dialect::Postgres {
            "id bigserial PRIMARY KEY"
        } else {
            "id INTEGER PRIMARY KEY AUTOINCREMENT"
        };
        raw::execute(&format!(
            "CREATE TABLE xa_async_posts ({id}, views bigint NOT NULL, name varchar(10) NOT NULL)"
        ))
        .run(&db)
        .await
        .unwrap();
        for (v, n) in [(10, "a"), (20, "b"), (30, "c")] {
            Item::new().views(v).name(n).create(&db).await.unwrap();
        }

        assert_eq!(Item::query().count_async(&db).wait().await.unwrap(), 3);
        assert_eq!(Item::query().sum_async(Item::views, &db).wait().await.unwrap(), Item::query().sum(Item::views, &db).await.unwrap());
        assert_eq!(Item::query().minimum_async(Item::views, &db).wait().await.unwrap(), Some(10));
        assert_eq!(Item::query().maximum_async(Item::views, &db).wait().await.unwrap(), Some(30));
        assert_eq!(Item::query().average_async(Item::views, &db).wait().await.unwrap(), Some(20.0));
        assert_eq!(Item::query().ids_async(&db).wait().await.unwrap().len(), 3);

        // One handle read twice is one statement.
        let mut h = Item::query().order_by(Item::id).load_async(&db);
        let a = h.get().await.unwrap().len();
        let b = h.get().await.unwrap().len();
        assert_eq!((a, b), (3, 3));

        // The failure shows when the handle is read, not when it is started.
        raw::execute("DROP TABLE xa_async_posts").run(&db).await.unwrap();
        let broken = Item::query().count_async(&db);
        assert!(broken.wait().await.is_err());
    }
}
