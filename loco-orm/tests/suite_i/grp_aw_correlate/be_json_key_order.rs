//! BE (D1036): a `Json<serde_json::Value>` column keeps the insertion order of an object's keys,
//! as a Rails `json` attribute does (a Ruby Hash is ordered). Found by the telemetry corpus app.
//! SQLite always (TEXT, order kept); Postgres `jsonb` (values only) when `ORM_PG_URL` is set.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use loco_orm::prelude::*;
use loco_orm::{raw, ConnectOptions, Json};
use serde_json::json;

#[model(table_name = "be_payloads")]
pub struct Payload {
    pub id: Id<Payload>,
    pub doc: Json<serde_json::Value>,
}

async fn checks(db: &Db, ddl: &str, ordered: bool) -> Result<()> {
    raw::execute(ddl).run().on(db).await?;
    Payload::insert_all([
        Payload::new().set(
            Payload::doc,
            Json(json!({"zeta": 1, "alpha": {"y": 2, "x": 3}, "mid": [1, 2]})),
        ),
        Payload::new().set(Payload::doc, Json(json!({"unit": "C", "seq": 7}))),
    ])
    .run()
    .on(db)
    .await?;
    let rows: Vec<Payload> = Payload::query().order(Payload::id).all().on(db).await?;
    let text: Vec<String> = rows
        .iter()
        .map(|p| serde_json::to_string(&p.doc.0).unwrap())
        .collect();
    if ordered {
        assert_eq!(text[0], r#"{"zeta":1,"alpha":{"y":2,"x":3},"mid":[1,2]}"#);
        assert_eq!(text[1], r#"{"unit":"C","seq":7}"#);
    }
    // Every dialect keeps the values; Postgres `jsonb` (what `Schema` declares) normalizes the
    // key order itself, in Rails too.
    assert_eq!(
        rows[0].doc.0,
        json!({"mid": [1, 2], "alpha": {"x": 3, "y": 2}, "zeta": 1})
    );
    raw::execute("DROP TABLE be_payloads").run().on(db).await?;
    Ok(())
}

#[tokio::test]
async fn json_object_keys_keep_insertion_order() -> Result<()> {
    let db = Db::connect_with(ConnectOptions::new("sqlite::memory:")).await?;
    checks(
        &db,
        "CREATE TABLE be_payloads (id INTEGER PRIMARY KEY AUTOINCREMENT, doc TEXT NOT NULL)",
        true,
    )
    .await?;
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("be_json_key_order: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect_with(ConnectOptions::new(url)).await?;
    raw::execute("DROP TABLE IF EXISTS be_payloads")
        .run()
        .on(&db)
        .await?;
    checks(
        &db,
        "CREATE TABLE be_payloads (id bigserial PRIMARY KEY, doc jsonb NOT NULL)",
        false,
    )
    .await
}
