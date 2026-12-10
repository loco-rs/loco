//! Migrations and models for the `bulkwrites` corpus app: set-based writes (`update_all`,
//! `delete_all`, `update_counters`, `touch_all`) with filters, joins, order and limit.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateBulkwrites;

impl Change for CreateBulkwrites {
    fn change(&self, s: &mut Schema) {
        s.create_table("accounts", |t| {
            t.id();
            t.string("name").limit(32);
            t.string("kind").limit(16);
            t.integer("balance").default(0);
            t.timestamp("created_at");
            t.timestamp("updated_at");
        });
        s.create_table("orders", |t| {
            t.id();
            t.big_integer("account_id");
            t.integer("total").default(0);
            t.string("status").limit(16);
            t.timestamp("updated_at");
            t.foreign_key("account_id", "accounts", "id");
        });
        s.create_table("topics", |t| {
            t.id();
            t.integer("replies_count").default(0);
            t.integer("views").default(0);
            t.timestamp("updated_at");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_bulkwrites", CreateBulkwrites),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
#[has_many(orders: Order)]
pub struct Account {
    pub id: Id<Account>,
    pub name: String,
    pub kind: String,
    #[column(default)]
    pub balance: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
#[belongs_to(account: Account)]
pub struct Order {
    pub id: Id<Order>,
    pub account_id: Id<Account>,
    #[column(default)]
    pub total: i32,
    pub status: String,
    pub updated_at: Timestamp,
}

#[model]
pub struct Topic {
    pub id: Id<Topic>,
    #[column(default)]
    pub replies_count: i32,
    #[column(default)]
    pub views: i32,
    pub updated_at: Timestamp,
}
