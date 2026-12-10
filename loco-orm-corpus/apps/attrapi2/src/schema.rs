//! Migrations and models, written from the guide alone.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateAttrapi2;

impl Change for CreateAttrapi2 {
    fn change(&self, s: &mut Schema) {
        s.create_table("docs", |t| {
            t.id();
            t.string("title").limit(20);
            t.string("body").limit(20).null();
            t.integer("qty").default(0);
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_attrapi2", CreateAttrapi2),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
pub struct Doc {
    pub id: Id<Doc>,
    pub title: String,
    pub body: Option<String>,
    #[column(default)]
    pub qty: i32,
}
