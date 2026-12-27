//! Migrations and models, written from the guide alone.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateErrors;

impl Change for CreateErrors {
    fn change(&self, s: &mut Schema) {
        s.create_table("owners", |t| {
            t.id();
            t.string("name").limit(16);
        });
        s.create_table("posts", |t| {
            t.id();
            t.string("title").limit(32);
            t.string("code").limit(16);
            t.integer("qty").default(0);
            t.bigint("owner_id");
            t.string("tag").limit(5);
            t.integer("small").default(0);
            t.unique("code");
            t.foreign_key("owners").column("owner_id");
            t.check_constraint("chk_posts_qty", "qty >= 0");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_errors", CreateErrors),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
pub struct Owner {
    pub id: Id<Owner>,
    pub name: String,
}

#[model]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
    pub code: String,
    #[column(default)]
    pub qty: i32,
    pub owner_id: Id<Owner>,
    pub tag: String,
    #[column(default)]
    pub small: i32,
}
