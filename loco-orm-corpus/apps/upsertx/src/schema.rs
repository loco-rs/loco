//! Migrations and models, written from the guide alone.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateUpsertx;

impl Change for CreateUpsertx {
    fn change(&self, s: &mut Schema) {
        s.create_table("items", |t| {
            t.id();
            t.string("sku").limit(16);
            t.string("name").limit(16);
            t.integer("qty").default(0);
            t.double("price").default(0);
            t.string("note").limit(16).null();
        });
        s.add_index("items", "sku").unique();
        s.add_index("items", "name").unique();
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
pub struct Item {
    pub id: Id<Item>,
    pub sku: String,
    pub name: String,
    #[column(default)]
    pub qty: i32,
    #[column(default)]
    pub price: f64,
    pub note: Option<String>,
}
