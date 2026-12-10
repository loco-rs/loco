//! Nullrel (XF, D1926): one table.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateNullrel;

impl Change for CreateNullrel {
    fn change(&self, s: &mut Schema) {
        s.create_table("things", |t| {
            t.id();
            t.string("name").limit(20);
            t.integer("qty");
            t.timestamp("created_at");
            t.timestamp("updated_at");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20261210000015, "create_nullrel", CreateNullrel),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
pub struct Thing {
    pub id: Id<Thing>,
    pub name: String,
    pub qty: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
