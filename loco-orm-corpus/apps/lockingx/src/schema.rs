//! Migrations and models, written from the guide alone.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateLockingx;

impl Change for CreateLockingx {
    fn change(&self, s: &mut Schema) {
        s.create_table("items", |t| {
            t.id();
            t.string("name").limit(16);
            t.integer("balance").default(0);
            t.integer("rev").default(0);
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_lockingx", CreateLockingx),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
pub struct Item {
    pub id: Id<Item>,
    pub name: String,
    #[column(default)]
    pub balance: i32,
    #[lock_version]
    #[column(default)]
    pub rev: i32,
}
