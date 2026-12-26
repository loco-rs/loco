//! Insertallx2 (D2005): bulk inserts and upserts, their errors and options. `items` has a unique `code`,
//! a partial unique index on `sku` (only active rows) and defaults; `stamped` has managed timestamps.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateInsertallx2;

impl Change for CreateInsertallx2 {
    fn change(&self, s: &mut Schema) {
        s.create_table("items", |t| {
            t.id();
            t.string("sku").limit(10).null();
            t.string("code").limit(10);
            t.integer("qty").default(5);
            t.boolean("active").default(true);
            t.unique("code");
            t.unique("sku")
                .name("index_items_on_sku_active")
                .where_("active");
        });
        s.create_table("stamped", |t| {
            t.id();
            t.string("name").limit(10);
            t.timestamps();
            t.unique("name");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260401000001, "create_insertallx2", CreateInsertallx2),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
pub struct Item {
    pub id: Id<Item>,
    pub sku: Option<String>,
    pub code: String,
    #[column(default)]
    pub qty: i32,
    #[column(default)]
    pub active: bool,
}

#[model(table_name = "stamped")]
pub struct Stamped {
    pub id: Id<Stamped>,
    pub name: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
