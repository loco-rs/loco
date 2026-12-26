//! Migrations and models.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateUpsertx;

impl Change for CreateUpsertx {
    fn change(&self, s: &mut Schema) {
        s.create_table("parts", |t| {
            t.id();
            t.string("sku").limit(16);
            t.string("code").limit(16);
            t.string("name").limit(32);
            t.integer("qty");
            t.integer("price");
            t.unique("sku");
            t.unique("code");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_upsertx", CreateUpsertx),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
pub struct Part {
    pub id: Id<Part>,
    pub sku: String,
    pub code: String,
    pub name: String,
    pub qty: i32,
    pub price: i32,
}
