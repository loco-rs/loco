//! Migrations and models, written from the guide alone.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateArrayjson;

impl Change for CreateArrayjson {
    fn change(&self, s: &mut Schema) {
        s.create_table("docs", |t| {
            t.id();
            t.json("meta");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_arrayjson", CreateArrayjson),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
pub struct Doc {
    pub id: Id<Doc>,
    pub meta: serde_json::Value,
}
