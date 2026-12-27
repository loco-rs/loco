//! Aggregatesx (XF, D2506): one table of entries to aggregate over.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateAggregatesx;

impl Change for CreateAggregatesx {
    fn change(&self, s: &mut Schema) {
        s.create_table("entries", |t| {
            t.id();
            t.string("grp").limit(10);
            t.string("sub").limit(10);
            t.integer("qty").null();
            t.decimal("price", 10, 2);
            t.double("ratio");
            t.date("born");
            t.string("label").limit(10).null();
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20261210000019, "create_aggregatesx", CreateAggregatesx),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
pub struct Entry {
    pub id: Id<Entry>,
    pub grp: String,
    pub sub: String,
    pub qty: Option<i32>,
    #[column(decimal(10, 2))]
    pub price: Decimal,
    pub ratio: f64,
    pub born: Date,
    pub label: Option<String>,
}
