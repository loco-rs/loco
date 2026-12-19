//! Migrations and models, written from the guide alone.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateSanitize;

impl Change for CreateSanitize {
    fn change(&self, s: &mut Schema) {
        s.create_table("items", |t| {
            t.id();
            t.string("name").limit(32);
            t.integer("qty").default(0);
            t.date("born");
            t.boolean("flag").default(false);
            t.timestamp("at");
            t.string("note").limit(16).null();
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_sanitize", CreateSanitize),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
pub struct Item {
    pub id: Id<Item>,
    pub name: String,
    pub qty: i32,
    pub born: Date,
    pub flag: bool,
    pub at: Timestamp,
    pub note: Option<String>,
}
