//! Reporting (XF, D1837): customers, orders, order items.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateReporting;

impl Change for CreateReporting {
    fn change(&self, s: &mut Schema) {
        s.create_table("customers", |t| {
            t.id();
            t.string("name").limit(20);
            t.string("region").limit(8);
            t.integer("tier");
        });
        s.create_table("orders", |t| {
            t.id();
            t.big_integer("customer_id");
            t.enum_text("status", ["open", "paid", "shipped", "void"]);
            t.integer("total");
            t.integer("day");
            t.index(&["customer_id"][..]);
            t.foreign_key("customer_id", "customers", "id");
        });
        s.create_table("order_items", |t| {
            t.id();
            t.big_integer("order_id");
            t.string("sku").limit(8);
            t.integer("qty");
            t.integer("price");
            t.index(&["order_id"][..]);
            t.foreign_key("order_id", "orders", "id");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20261210000003, "create_reporting", CreateReporting),
    )
    .up()
    .await
    .expect("migrate");
}

#[db_enum(text)]
pub enum Status {
    Open,
    Paid,
    Shipped,
    Void,
}

#[model]
#[has_many(orders: Order)]
pub struct Customer {
    pub id: Id<Customer>,
    pub name: String,
    pub region: String,
    pub tier: i32,
}

#[model]
#[belongs_to(customer: Customer)]
#[has_many(items: Item)]
pub struct Order {
    pub id: Id<Order>,
    pub customer_id: Id<Customer>,
    pub status: Status,
    pub total: i32,
    pub day: i32,
}

#[model(table_name = "order_items")]
#[belongs_to(order: Order)]
pub struct Item {
    pub id: Id<Item>,
    pub order_id: Id<Order>,
    pub sku: String,
    pub qty: i32,
    pub price: i32,
}
