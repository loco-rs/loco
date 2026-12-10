//! Migrations and models, written from the guide alone.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateCalcs;

impl Change for CreateCalcs {
    fn change(&self, s: &mut Schema) {
        s.create_table("products", |t| {
            t.id();
            t.string("name").limit(30);
            t.string("category").limit(20);
            t.decimal("price", 10, 2).null();
            t.integer("qty").null();
            t.double("weight").null();
            t.big_integer("big").null();
            t.date("shipped_on").null();
            t.timestamp("seen_at").null();
            t.boolean("active").default(false);
        });
        s.create_table("orders", |t| {
            t.id();
            t.string("region").limit(10);
            t.string("customer").limit(10);
        });
        s.create_table("line_items", |t| {
            t.id();
            t.big_integer("order_id");
            t.big_integer("product_id");
            t.integer("qty");
            t.index("order_id");
            t.index("product_id");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_calcs", CreateCalcs),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
#[has_many(line_items: LineItem)]
pub struct Product {
    pub id: Id<Product>,
    pub name: String,
    pub category: String,
    pub price: Option<Decimal>,
    pub qty: Option<i32>,
    pub weight: Option<f64>,
    pub big: Option<i64>,
    pub shipped_on: Option<Date>,
    pub seen_at: Option<Timestamp>,
    pub active: bool,
}

#[model]
#[has_many(line_items: LineItem)]
pub struct Order {
    pub id: Id<Order>,
    pub region: String,
    pub customer: String,
}

#[model]
#[belongs_to(order: Order)]
#[belongs_to(product: Product)]
pub struct LineItem {
    pub id: Id<LineItem>,
    pub order_id: Id<Order>,
    pub product_id: Id<Product>,
    pub qty: i32,
}
