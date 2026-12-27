//! Predicates (D1905): one table of nullable columns for the where clause.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreatePredicates;

impl Change for CreatePredicates {
    fn change(&self, s: &mut Schema) {
        s.create_table("items", |t| {
            t.id();
            t.integer("a").null();
            t.integer("b").null();
            t.string("name").limit(20).null();
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260401000001, "create_predicates", CreatePredicates),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
pub struct Item {
    pub id: Id<Item>,
    pub a: Option<i32>,
    pub b: Option<i32>,
    pub name: Option<String>,
}
