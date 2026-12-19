//! CM (D905): `bool_at` reads a JSON boolean: `true`/`false` only, never the string `"true"`
//! or the number 1. SQLite always; Postgres when `ORM_PG_URL` is set.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use loco_orm::expr::JsonPath;
use loco_orm::prelude::*;
use loco_orm::{raw, ConnectOptions, Json};
use serde_json::json;

#[model(table_name = "cm_flags")]
pub struct Flag {
    pub id: Id<Flag>,
    pub label: String,
    pub doc: Json<serde_json::Value>,
}

async fn checks(db: &Db, ddl: &str) -> Result<()> {
    raw::execute(ddl).run().on(db).await?;
    for (label, doc) in [
        ("yes", json!({"on": true})),
        ("no", json!({"on": false})),
        ("str", json!({"on": "true"})),
        ("num", json!({"on": 1})),
        ("missing", json!({})),
        ("deep", json!({"a": {"on": true}})),
    ] {
        Flag::new()
            .set(Flag::label, label)
            .set(Flag::doc, Json(doc))
            .create()
            .on(db)
            .await?;
    }
    let on = Flag::filter(Flag::doc.bool_at(&["on"]).eq(true))
        .order(Flag::id)
        .all()
        .on(db)
        .await?;
    assert_eq!(
        on.iter().map(|f| f.label.as_str()).collect::<Vec<_>>(),
        ["yes"]
    );
    let off = Flag::filter(Flag::doc.bool_at(&["on"]).eq(false))
        .all()
        .on(db)
        .await?;
    assert_eq!(
        off.iter().map(|f| f.label.as_str()).collect::<Vec<_>>(),
        ["no"]
    );
    let deep = Flag::filter(Flag::doc.bool_at(&["a", "on"]).eq(true))
        .all()
        .on(db)
        .await?;
    assert_eq!(deep.len(), 1);
    raw::execute("DROP TABLE cm_flags").run().on(db).await?;
    Ok(())
}

#[tokio::test]
async fn bool_at_on_both_dialects() -> Result<()> {
    let db = Db::connect_with(ConnectOptions::new("sqlite::memory:")).await?;
    checks(&db, "CREATE TABLE cm_flags (id INTEGER PRIMARY KEY AUTOINCREMENT, label TEXT NOT NULL, doc TEXT NOT NULL)").await?;
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("cm_json_bool: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect_with(ConnectOptions::new(url)).await?;
    raw::execute("DROP TABLE IF EXISTS cm_flags")
        .run()
        .on(&db)
        .await?;
    checks(
        &db,
        "CREATE TABLE cm_flags (id bigserial PRIMARY KEY, label text NOT NULL, doc jsonb NOT NULL)",
    )
    .await
}
