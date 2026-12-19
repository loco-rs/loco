//! Unit IN (D773): `LenientJson<T>`, a JSON column read as Rails reads one: stored text that is
//! not JSON is `nil` with the text kept (`payload_before_type_cast`), and an update replaces it.
//! SQLite always, PostgreSQL when `ORM_PG_URL` is set. `docs/guide/querying.md` (§217).

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;
use serde_json::{json, Value};

#[model(table_name = "in_lj_items")]
pub struct Item {
    pub id: Id<Item>,
    pub payload: Option<LenientJson<Value>>,
}

const SQLITE_DDL: [&str; 1] =
    ["CREATE TABLE in_lj_items (id INTEGER PRIMARY KEY AUTOINCREMENT, payload json)"];
const POSTGRES_DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS in_lj_items",
    "CREATE TABLE in_lj_items (id bigserial PRIMARY KEY, payload jsonb)",
];

async fn every_check(db: &Db, ddl: &[&str], can_store_invalid: bool) -> Result<()> {
    for s in ddl {
        raw::execute(s).run().on(db).await?;
    }
    // A valid document reads as itself, with its text.
    let item = Item::new()
        .set(Item::payload, LenientJson::new(json!({"a": [1, 2]})))
        .create()
        .on(db)
        .await?;
    let found = Item::find(item.id).on(db).await?;
    let payload = found.payload.clone().unwrap();
    assert_eq!(payload.value, Some(json!({"a": [1, 2]})));
    assert_eq!(
        serde_json::from_str::<Value>(&payload.raw).unwrap(),
        json!({"a": [1, 2]})
    );

    // A NULL column is still `None`.
    let empty = Item::new().create().on(db).await?;
    assert!(Item::find(empty.id).on(db).await?.payload.is_none());

    if can_store_invalid {
        raw::execute(&format!(
            "UPDATE in_lj_items SET payload = '---' WHERE id = {}",
            item.id.get()
        ))
        .run()
        .on(db)
        .await?;
        let found = Item::find(item.id).on(db).await?;
        let payload = found.payload.clone().unwrap();
        assert_eq!(payload.raw, "---");
        assert_eq!(payload.value, None);
        // An update replaces the invalid text.
        let updated = found
            .change()
            .set(Item::payload, LenientJson::new(json!("no longer invalid")))
            .update()
            .on(db)
            .await?;
        assert_eq!(
            updated.payload.unwrap().value,
            Some(json!("no longer invalid"))
        );
        let again = Item::find(item.id).on(db).await?.payload.unwrap();
        assert_eq!(again.value, Some(json!("no longer invalid")));
    }
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL, true).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("in_lenient_json: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    // `jsonb` rejects invalid text on write, so only the valid and NULL reads apply.
    every_check(&db, &POSTGRES_DDL, false).await?;
    raw::execute("DROP TABLE in_lj_items").run().on(&db).await?;
    Ok(())
}
