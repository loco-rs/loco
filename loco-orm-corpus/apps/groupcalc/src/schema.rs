//! Migrations and models.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateGroupcalc;

impl Change for CreateGroupcalc {
    fn change(&self, s: &mut Schema) {
        s.create_table("reps", |t| {
            t.id();
            t.string("name").limit(32);
        });
        s.create_table("customers", |t| {
            t.id();
            t.big_integer("rep_id");
            t.string("name").limit(32);
            t.string("tier").limit(8);
            t.foreign_key("rep_id", "reps", "id");
        });
        s.create_table("orders", |t| {
            t.id();
            t.big_integer("customer_id");
            t.string("status").limit(8);
            t.string("channel").limit(8);
            t.integer("amount_cents");
            t.integer("qty");
            t.foreign_key("customer_id", "customers", "id");
        });
        s.create_table("items", |t| {
            t.id();
            t.big_integer("order_id");
            t.string("sku").limit(16);
            t.foreign_key("order_id", "orders", "id");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_groupcalc", CreateGroupcalc),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
#[has_many(customers: Customer)]
#[has_many(orders: Order, through = customers, source = orders)]
pub struct Rep {
    pub id: Id<Rep>,
    pub name: String,
}

#[model]
#[belongs_to(rep: Rep)]
#[has_many(orders: Order)]
pub struct Customer {
    pub id: Id<Customer>,
    pub rep_id: Id<Rep>,
    pub name: String,
    pub tier: String,
}

#[model]
#[belongs_to(customer: Customer)]
#[has_many(items: Item)]
pub struct Order {
    pub id: Id<Order>,
    pub customer_id: Id<Customer>,
    pub status: String,
    pub channel: String,
    pub amount_cents: i32,
    pub qty: i32,
}

#[model]
#[belongs_to(order: Order)]
pub struct Item {
    pub id: Id<Item>,
    pub order_id: Id<Order>,
    pub sku: String,
}
