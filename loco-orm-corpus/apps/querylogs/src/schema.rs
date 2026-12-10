//! Querylogs (XF, D1871): one table of notes.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateQuerylogs;

impl Change for CreateQuerylogs {
    fn change(&self, s: &mut Schema) {
        s.create_table("notes", |t| {
            t.id();
            t.string("body").limit(20);
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20261210000010, "create_querylogs", CreateQuerylogs),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
pub struct Note {
    pub id: Id<Note>,
    pub body: String,
}
