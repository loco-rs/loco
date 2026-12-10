//! Decimalx (D2804): decimal columns of several scales beside a float column, on SQLite and PostgreSQL.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;
use rust_decimal::Decimal;

pub struct CreateLines;

impl Change for CreateLines {
    fn change(&self, s: &mut Schema) {
        s.create_table("lines", |t| {
            t.id();
            t.string("name").limit(10);
            t.decimal("price", 8, 2).null();
            t.decimal("rate", 14, 6).null();
            t.integer("qty");
            t.double("ratio").null();
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260402000100, "create_lines", CreateLines),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
pub struct Line {
    pub id: Id<Line>,
    pub name: String,
    #[column(decimal(8, 2))]
    #[validate(numericality(greater_than = Decimal::ZERO, allow_nil))]
    pub price: Option<Decimal>,
    #[column(decimal(14, 6))]
    pub rate: Option<Decimal>,
    pub qty: i32,
    pub ratio: Option<f64>,
}
