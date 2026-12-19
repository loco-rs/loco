//! Multidb (XF, D2501): one table, in every database.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateMultidb;

impl Change for CreateMultidb {
    fn change(&self, s: &mut Schema) {
        s.create_table("widgets", |t| {
            t.id();
            t.string("name").limit(20);
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20261210000016, "create_multidb", CreateMultidb),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
pub struct Widget {
    pub id: Id<Widget>,
    pub name: String,
}
