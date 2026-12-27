//! Migrations, written from the guide alone.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateRawsql;

impl Change for CreateRawsql {
    fn change(&self, s: &mut Schema) {
        s.create_table("items", |t| {
            t.id();
            t.string("name").limit(20);
            t.integer("qty").default(0);
            t.string("note").limit(20).null();
            t.double("price").default(0);
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_rawsql", CreateRawsql),
    )
    .up()
    .await
    .expect("migrate");
}
