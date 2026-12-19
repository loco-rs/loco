//! Unit IN (D774): a `json[]` / `jsonb[]` column as `Vec<Json<T>>`. PostgreSQL only (SQLite has
//! no arrays: reading or binding one is `Unsupported`). Run with `ORM_PG_URL`.
//! `docs/guide/querying.md` (§236).

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;
use serde_json::{json, Value};

#[model(table_name = "in_ja_items")]
pub struct Item {
    pub id: Id<Item>,
    pub objects: Option<Vec<Json<Value>>>,
}

async fn round_trip(db: &Db, element: &str) -> Result<()> {
    raw::execute("DROP TABLE IF EXISTS in_ja_items")
        .run()
        .on(db)
        .await?;
    raw::execute(&format!(
        "CREATE TABLE in_ja_items (id bigserial PRIMARY KEY, objects {element}[])"
    ))
    .run()
    .on(db)
    .await?;
    let docs = vec![Json(json!({"foo": "bar"})), Json(json!([1, "two", null]))];
    let item = Item::new()
        .set(Item::objects, Some(docs.clone()))
        .create()
        .on(db)
        .await?;
    let found = Item::find(item.id).on(db).await?;
    assert_eq!(found.objects, Some(docs.clone()));
    // A document with quotes and backslashes survives; NULL stays `None`.
    let tricky = vec![Json(json!({"q": "a \"b\" \\ c"}))];
    let updated = found
        .change()
        .set(Item::objects, Some(tricky.clone()))
        .update()
        .on(db)
        .await?;
    assert_eq!(Item::find(updated.id).on(db).await?.objects, Some(tricky));
    let empty = Item::new().create().on(db).await?;
    assert!(Item::find(empty.id).on(db).await?.objects.is_none());
    Ok(())
}

#[tokio::test]
async fn json_array_round_trips_on_postgres() {
    let Ok(url) = crate::common::pg_url() else {
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    round_trip(&db, "jsonb").await.unwrap();
    round_trip(&db, "json").await.unwrap();
}
