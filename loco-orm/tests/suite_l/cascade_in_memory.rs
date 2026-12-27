//! `update_cascading` sets the owner's new key in the children in memory too (Rails sets it on the
//! loaded child of a `has_one` or `has_many`).
//!
//! `SQLite` always, PostgreSQL when `ORM_PG_URL` is set.

use loco_orm::prelude::*;
use loco_orm::raw;

use crate::common;

#[model(table_name = "cm_orders", primary_key = (shop_id, id))]
#[has_many(lines: Line, foreign_key = (shop_id, order_id))]
pub struct Order {
    pub shop_id: i64,
    pub id: i64,
    #[validate(length(maximum = 5))]
    pub note: String,
}

/// Its key columns are narrower than the order's.
#[model(table_name = "cm_lines")]
pub struct Line {
    pub id: Id<Line>,
    pub shop_id: Option<i32>,
    pub order_id: Option<i32>,
    #[lock_version]
    pub lock_version: i32,
}

#[tokio::test]
async fn the_children_in_hand_have_the_new_key() {
    let mut dbs = vec![Db::connect("sqlite::memory:").await.unwrap()];
    dbs.extend(common::pg("cm_cascade").await);
    for db in &dbs {
        let id = match db.dialect() {
            loco_orm::Dialect::Postgres => "id BIGSERIAL PRIMARY KEY",
            _ => "id INTEGER PRIMARY KEY AUTOINCREMENT",
        };
        for table in [
            "CREATE TABLE cm_orders (shop_id BIGINT NOT NULL, id BIGINT NOT NULL, note TEXT NOT NULL, PRIMARY KEY (shop_id, id))".to_owned(),
            format!("CREATE TABLE cm_lines ({id}, shop_id INTEGER, order_id INTEGER, lock_version INTEGER NOT NULL DEFAULT 0)"),
        ] {
            raw::execute(&table).run().on(db).await.unwrap();
        }
        let order = Order::new()
            .set(Order::shop_id, 1)
            .set(Order::id, 2)
            .set(Order::note, "a")
            .create()
            .on(db)
            .await
            .unwrap();
        let line = |shop: i32| {
            Line::new()
                .set(Line::shop_id, shop)
                .set(Line::order_id, 2)
                .create()
        };
        let mut lines = vec![line(1).on(db).await.unwrap(), line(1).on(db).await.unwrap()];
        let mut other = line(9).on(db).await.unwrap();

        // A write that fails leaves them.
        let refused = order
            .clone()
            .change()
            .set(Order::shop_id, 3)
            .set(Order::note, "too long")
            .update_cascading(Order::lines, &mut lines)
            .on(db)
            .await;
        assert!(refused.is_err());
        assert!(lines.iter().all(|line| line.shop_id == Some(1)));

        let order = order
            .change()
            .set(Order::shop_id, 3)
            .update_cascading(Order::lines, lines.iter_mut().chain([&mut other]))
            .on(db)
            .await
            .unwrap();
        assert_eq!(order.shop_id, 3);
        assert_eq!(other.shop_id, Some(9), "no child of this order");
        for line in lines {
            assert_eq!((line.shop_id, line.order_id), (Some(3), Some(2)));
            assert_eq!(Line::find(line.id).on(db).await.unwrap(), line);
            // Its lock version is the row's: a write of it is not stale.
            line.change()
                .set(Line::order_id, None)
                .update()
                .on(db)
                .await
                .unwrap();
        }
    }
}
