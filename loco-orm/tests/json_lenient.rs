//! `LenientJson` (D913): Rails' `SQLite3JSONTest#test_invalid_json_can_be_updated`. A stored
//! text that is not JSON reads as no document, keeps the stored text, and can be overwritten.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table = "jl_data")]
pub struct Data {
    pub id: Id<Data>,
    pub payload: LenientJson<serde_json::Value>,
}

#[tokio::test]
async fn test_invalid_json_can_be_updated() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    raw::execute(
        "CREATE TABLE jl_data (id INTEGER PRIMARY KEY AUTOINCREMENT, payload TEXT NOT NULL)",
    )
    .run(&db)
    .await
    .unwrap();
    let row = Data::new()
        .payload(LenientJson::new(serde_json::json!({"a": 1})))
        .create(&db)
        .await
        .unwrap();
    raw::execute("UPDATE jl_data SET payload = '---'")
        .run(&db)
        .await
        .unwrap();

    let again = Data::find(Id::new(*row.id.get()), &db).await.unwrap();
    assert!(again.payload.is_invalid());
    assert_eq!(again.payload.value, None);
    assert_eq!(again.payload.raw.as_deref(), Some("---"));

    // Rails: `model.update(payload: ...)` overwrites the invalid text.
    again
        .change()
        .payload(LenientJson::new(serde_json::json!("no longer invalid")))
        .update(&db)
        .await
        .unwrap();
    let fixed = Data::find(Id::new(*row.id.get()), &db).await.unwrap();
    assert!(!fixed.payload.is_invalid());
    assert_eq!(
        fixed.payload.value,
        Some(serde_json::json!("no longer invalid"))
    );
}
