//! Dirty (XF, D1865): one table of gadgets.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;
use rust_decimal::Decimal;

pub struct CreateDirty;

impl Change for CreateDirty {
    fn change(&self, s: &mut Schema) {
        s.create_table("gadgets", |t| {
            t.id();
            t.string("name").limit(20).null();
            t.string("color").limit(12);
            t.integer("legs");
            t.decimal("price", 8, 2);
            t.json("tags").null();
            t.date("born").null();
            t.boolean("active");
            t.timestamp("created_at");
            t.timestamp("updated_at");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20261210000008, "create_dirty", CreateDirty),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
pub struct Gadget {
    pub id: Id<Gadget>,
    pub name: Option<String>,
    pub color: String,
    pub legs: i32,
    pub price: Decimal,
    pub tags: Option<Json<serde_json::Value>>,
    pub born: Option<Date>,
    pub active: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
