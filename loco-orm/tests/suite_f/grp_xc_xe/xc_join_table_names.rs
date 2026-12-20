//! `create_join_table` names its columns with Rails' `singularize` (`people` is `person_id`, `categories`
//! `category_id`, `statuses` `status_id`, `children` `child_id`; D1934). SQLite.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;
use loco_orm::raw;

struct Join;
impl Change for Join {
    fn change(&self, s: &mut Schema) {
        s.create_join_table("people", "tags", |_| {});
        s.create_join_table("categories", "children", |_| {});
        s.create_join_table("statuses", "buses", |_| {});
        s.create_join_table("addresses", "analyses", |_| {});
        s.create_join_table("news", "series", |_| {});
    }
}

async fn columns(db: &Db, table: &str) -> Vec<String> {
    raw::query::<(String,)>(&format!(
        "SELECT name FROM pragma_table_info('{table}') ORDER BY cid"
    ))
    .all()
    .on(db)
    .await
    .unwrap()
    .into_iter()
    .map(|(n,)| n)
    .collect()
}

#[tokio::test]
async fn join_table_columns_are_singular_as_rails_has_them() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    Migrator::new(&db, Migrations::new().add(20_260_301_000_001, "join", Join))
        .up()
        .await
        .unwrap();
    assert_eq!(columns(&db, "people_tags").await, ["person_id", "tag_id"]);
    assert_eq!(
        columns(&db, "categories_children").await,
        ["category_id", "child_id"]
    );
    assert_eq!(
        columns(&db, "buses_statuses").await,
        ["status_id", "bus_id"]
    );
    assert_eq!(
        columns(&db, "addresses_analyses").await,
        ["address_id", "analysis_id"]
    );
    assert_eq!(columns(&db, "news_series").await, ["news_id", "series_id"]);
}
