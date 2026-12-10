//! Locks (D1846): migrations and models. Accounts carry an optimistic `lock_version`; entries are
//! the rows the savepoint steps write and roll back.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateLocks;

impl Change for CreateLocks {
    fn change(&self, s: &mut Schema) {
        s.create_table("accounts", |t| {
            t.id();
            t.string("owner").limit(20);
            t.integer("balance");
            t.lock_version();
            t.timestamp("created_at");
            t.timestamp("updated_at");
            t.unique("owner");
        });
        s.create_table("entries", |t| {
            t.id();
            t.big_integer("account_id");
            t.integer("delta");
            t.string("note").limit(30);
            t.timestamp("created_at");
            t.foreign_key("account_id", "accounts", "id");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260401000001, "create_locks", CreateLocks),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
pub struct Account {
    pub id: Id<Account>,
    pub owner: String,
    pub balance: i32,
    #[lock_version]
    pub lock_version: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct Entry {
    pub id: Id<Entry>,
    pub account_id: Id<Account>,
    pub delta: i32,
    pub note: String,
    pub created_at: Timestamp,
}
