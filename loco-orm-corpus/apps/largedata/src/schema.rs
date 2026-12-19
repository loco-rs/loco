//! Migrations and models for the `largedata` corpus app: big text, binary with NULs, unicode.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateLargedata;

impl Change for CreateLargedata {
    fn change(&self, s: &mut Schema) {
        s.create_table("docs", |t| {
            t.id();
            t.string("title").limit(255);
            t.text("body");
            t.binary("data").null();
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_largedata", CreateLargedata),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
pub struct Doc {
    pub id: Id<Doc>,
    pub title: String,
    pub body: String,
    pub data: Option<Vec<u8>>,
}
