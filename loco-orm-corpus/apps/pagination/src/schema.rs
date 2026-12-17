//! Migrations and models, written from the guide alone.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateItems;

impl Change for CreateItems {
    fn change(&self, s: &mut Schema) {
        s.create_table("items", |t| {
            t.id();
            t.string("name").limit(30);
            t.integer("grp");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_items", CreateItems),
    )
    .up()
    .await
    .expect("migrate");
}

#[model(table_name = "items")]
pub struct Item {
    pub id: Id<Item>,
    pub name: String,
    pub grp: i32,
}
