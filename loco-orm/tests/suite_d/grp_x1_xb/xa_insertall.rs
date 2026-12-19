//! Unit XA (D2005): `upsert_all` with a partial unique index named by its SQL predicate, and a `created_at` the
//! caller gives is updated like any other given column (Rails `updatable_columns = keys - readonly - unique_by`).

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::common;

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

#[model(table_name = "xa_ia_items")]
pub struct Item {
    pub id: Id<Item>,
    pub sku: Option<String>,
    pub qty: i32,
    pub active: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

const fn at(secs: i64) -> Timestamp {
    chrono::DateTime::from_timestamp(secs, 0).unwrap()
}

#[tokio::test]
async fn partial_index_predicate_and_given_created_at() {
    for db in common::dbs("xa_insertall").await {
        raw::execute("DROP TABLE IF EXISTS xa_ia_items")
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
            "CREATE TABLE xa_ia_items ({id}, sku varchar(10), qty integer NOT NULL, active boolean NOT NULL, created_at timestamp NOT NULL, updated_at timestamp NOT NULL)"
        ))
        .run().on(&db)
        .await
        .unwrap();
        raw::execute("CREATE UNIQUE INDEX xa_ia_sku_active ON xa_ia_items (sku) WHERE active")
            .run()
            .on(&db)
            .await
            .unwrap();
        let row = |sku: &str, qty: i32, active: bool, t: i64| {
            Item::new()
                .set(Item::sku, Some(sku.to_owned()))
                .set(Item::qty, qty)
                .set(Item::active, active)
                .set(Item::created_at, at(t))
                .set(Item::updated_at, at(t))
        };
        Item::insert_all([row("a", 1, true, 100), row("a", 2, false, 100)])
            .run()
            .on(&db)
            .await
            .unwrap();

        // The conflict target names the index's own predicate: only the active "a" conflicts.
        Item::upsert_all([row("a", 9, true, 200)])
            .on_conflict(Item::sku)
            .target_where_sql("active")
            .update((Item::qty,))
            .run()
            .on(&db)
            .await
            .unwrap();
        let rows = Item::query().order(Item::id).all().on(&db).await.unwrap();
        assert_eq!(rows.iter().map(|r| r.qty).collect::<Vec<_>>(), [9, 2]);

        // A created_at the caller gives is a key like any other: updated on a conflict with record_timestamps(false).
        Item::upsert_all([row("a", 9, true, 300)])
            .on_conflict(Item::sku)
            .target_where_sql("active")
            .update_all_columns()
            .record_timestamps(false)
            .run()
            .on(&db)
            .await
            .unwrap();
        let first = Item::find(rows[0].id).on(&db).await.unwrap();
        assert_eq!((first.created_at, first.updated_at), (at(300), at(300)));
    }
}
