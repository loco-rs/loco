//! Migrations and models, written from the guide alone.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateI18nerr;

impl Change for CreateI18nerr {
    fn change(&self, s: &mut Schema) {
        s.create_table("posts", |t| {
            t.id();
            t.string("title").limit(40);
            t.integer("views").default(0);
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_i18nerr", CreateI18nerr),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
pub struct Post {
    pub id: Id<Post>,
    #[validate(presence, length(minimum = 5))]
    pub title: String,
    #[validate(numericality(greater_than = 0))]
    pub views: i32,
}
