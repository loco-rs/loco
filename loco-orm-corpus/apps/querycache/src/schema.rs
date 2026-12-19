//! Migrations and models, written from the guide alone.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateQuerycache;

impl Change for CreateQuerycache {
    fn change(&self, s: &mut Schema) {
        s.create_table("items", |t| {
            t.id();
            t.string("code").limit(32);
            t.integer("qty").default(0);
            t.string("secret").limit(32).default("");
            t.unique("code");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_querycache", CreateQuerycache),
    )
    .up()
    .await
    .expect("migrate");
}

#[model(table_name = "items", ignored_columns = ["secret"])]
pub struct Item {
    pub id: Id<Item>,
    #[column(readonly)]
    #[validate(uniqueness)]
    pub code: String,
    #[column(default)]
    pub qty: i32,
}
