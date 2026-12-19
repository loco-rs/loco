//! Migrations and models: one table, two models over it (managed stamps and none).

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateTimestampsx;

impl Change for CreateTimestampsx {
    fn change(&self, s: &mut Schema) {
        s.create_table("entries", |t| {
            t.id();
            t.string("title").limit(32);
            t.integer("hits");
            t.timestamp("created_at").null();
            t.timestamp("updated_at").null();
            t.date("created_on").null();
            t.date("updated_on").null();
            t.unique("title");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_timestampsx", CreateTimestampsx),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
pub struct Entry {
    pub id: Id<Entry>,
    pub title: String,
    pub hits: i32,
    #[timestamp(created)]
    pub created_at: Option<Timestamp>,
    #[timestamp(updated)]
    pub updated_at: Option<Timestamp>,
    #[timestamp(created)]
    pub created_on: Option<Date>,
    #[timestamp(updated)]
    pub updated_on: Option<Date>,
}
