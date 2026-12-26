//! Findersx2 (D2006): finders and their errors over one table of six items with a unique `name`.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateFindersx2;

impl Change for CreateFindersx2 {
    fn change(&self, s: &mut Schema) {
        s.create_table("items", |t| {
            t.id();
            t.string("name").limit(10);
            t.integer("grp");
            t.integer("qty");
            t.unique("name");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260401000001, "create_findersx2", CreateFindersx2),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
pub struct Item {
    pub id: Id<Item>,
    pub name: String,
    pub grp: i32,
    pub qty: i32,
}
