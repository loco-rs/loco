//! `invert_where` of a query with no condition is Rails' `WHERE NOT ()`: an error, not the whole table;
//! a `none` relation stays `none`.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "d2613_items")]
pub struct Item {
    pub id: Id<Item>,
    pub name: String,
}

#[tokio::test]
async fn invert_where_without_a_condition_is_refused() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    raw::execute(
        "CREATE TABLE d2613_items (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    )
    .run()
    .on(&db)
    .await
    .unwrap();
    Item::new()
        .set(Item::name, "a")
        .create()
        .on(&db)
        .await
        .unwrap();
    assert!(Item::query().invert_where().all().on(&db).await.is_err());
    assert_eq!(
        Item::none().invert_where().count().on(&db).await.unwrap(),
        0
    );
    assert_eq!(
        Item::filter(Item::name.eq("a"))
            .invert_where()
            .count()
            .on(&db)
            .await
            .unwrap(),
        0
    );
}
