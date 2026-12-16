//! Migrations and models, written from the guide alone.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateShards;

impl Change for CreateShards {
    fn change(&self, s: &mut Schema) {
        s.create_table("items", |t| {
            t.id();
            t.string("name").limit(32);
            t.integer("qty").default(0);
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_shards", CreateShards),
    )
    .up()
    .await
    .expect("migrate");
}

#[model(table_name = "items")]
pub struct Item {
    pub id: Id<Item>,
    pub name: String,
    #[column(default)]
    pub qty: i32,
}
