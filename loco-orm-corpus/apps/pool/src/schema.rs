//! One table, one model.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreatePool;

impl Change for CreatePool {
    fn change(&self, s: &mut Schema) {
        s.create_table("things", |t| {
            t.id();
            t.string("name").limit(32);
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_pool", CreatePool),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
pub struct Thing {
    pub id: i64,
    pub name: String,
}
