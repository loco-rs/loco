//! Migrations and models, written from the guide alone.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateTypecast;

impl Change for CreateTypecast {
    fn change(&self, s: &mut Schema) {
        s.create_table("items", |t| {
            t.id();
            t.integer("qty").null();
            t.double("ratio").null();
            t.boolean("flag").null();
            t.date("born").null();
            t.timestamp("at").null();
            t.decimal("price", 10, 2).null();
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_typecast", CreateTypecast),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
pub struct Item {
    pub id: Id<Item>,
    pub qty: Option<i64>,
    pub ratio: Option<f64>,
    pub flag: Option<bool>,
    pub born: Option<Date>,
    pub at: Option<Timestamp>,
    pub price: Option<Decimal>,
}
