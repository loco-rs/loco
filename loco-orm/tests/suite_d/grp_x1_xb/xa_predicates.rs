//! Unit XA (D1905): Rails' `where(col: range)` (endless, beginless, exclusive) and `where(col: [1, nil])`,
//! on SQLite and, with `ORM_PG_URL`, PostgreSQL. Rails: `range_handler.rb`, `array_handler.rb`.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::common;

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

#[model(table_name = "xa_pred_items")]
pub struct Item {
    pub id: Id<Item>,
    pub a: Option<i32>,
}

async fn ids(q: Query<Item>, db: &Db) -> Vec<i64> {
    q.order(Item::id)
        .ids()
        .on(db)
        .await
        .unwrap()
        .into_iter()
        .map(Id::into_inner)
        .collect()
}

#[tokio::test]
async fn ranges_and_lists_with_nil_follow_rails() {
    for db in common::dbs("xa_predicates").await {
        raw::execute("DROP TABLE IF EXISTS xa_pred_items")
            .run()
            .on(&db)
            .await
            .unwrap();
        let id = if db.dialect() == Dialect::Postgres {
            "id bigserial PRIMARY KEY"
        } else {
            "id INTEGER PRIMARY KEY AUTOINCREMENT"
        };
        raw::execute(&format!("CREATE TABLE xa_pred_items ({id}, a integer)"))
            .run()
            .on(&db)
            .await
            .unwrap();
        for a in [Some(1), Some(2), Some(3), None, Some(5)] {
            Item::new().set(Item::a, a).create().on(&db).await.unwrap();
        }
        let sql = |c: Cond<Item>| Item::filter(c).to_sql(db.dialect()).unwrap();

        // 1,2,3,NULL,5 are ids 1..=5.
        assert_eq!(
            ids(Item::filter(Item::a.in_range(2..)), &db).await,
            [2, 3, 5]
        );
        assert_eq!(ids(Item::filter(Item::a.in_range(..=2)), &db).await, [1, 2]);
        assert_eq!(ids(Item::filter(Item::a.in_range(..2)), &db).await, [1]);
        assert_eq!(ids(Item::filter(Item::a.in_range(2..5)), &db).await, [2, 3]);
        assert_eq!(
            ids(Item::filter(Item::a.in_range(2..=5)), &db).await,
            [2, 3, 5]
        );
        assert_eq!(
            ids(Item::filter(Item::a.in_range::<_, i32>(..)), &db).await,
            [1, 2, 3, 4, 5]
        );
        // A range is BETWEEN only when both ends are included (Arel `between`).
        assert!(sql(Item::a.in_range(2..=5)).contains("BETWEEN"));
        assert!(!sql(Item::a.in_range(2..5)).contains("BETWEEN"));
        // NOT of a range leaves the NULL row out.
        assert_eq!(
            ids(Item::filter(!Item::a.in_range(2..=3)), &db).await,
            [1, 5]
        );

        // `where(a: [1, nil])`: IN plus IS NULL; `!` is NOT (a IN (1) OR a IS NULL).
        assert_eq!(
            ids(Item::filter(Item::a.in_list_nullable([Some(1), None])), &db).await,
            [1, 4]
        );
        assert_eq!(
            ids(
                Item::filter(!Item::a.in_list_nullable([Some(1), None])),
                &db
            )
            .await,
            [2, 3, 5]
        );
        assert_eq!(
            ids(Item::filter(Item::a.in_list_nullable([None::<i32>])), &db).await,
            [4]
        );
        assert_eq!(
            ids(
                Item::filter(Item::a.in_list_nullable(Vec::<Option<i32>>::new())),
                &db
            )
            .await,
            Vec::<i64>::new()
        );
        // NOT IN with a NULL row: the NULL row is not "not in".
        assert_eq!(
            ids(Item::filter(Item::a.not_in_list([1, 2])), &db).await,
            [3, 5]
        );
    }
}
