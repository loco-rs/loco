//! Migrations and models for the concurrency app, written from the guide.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateTables;
impl Change for CreateTables {
    fn change(&self, s: &mut Schema) {
        s.create_table("accounts", |t| {
            t.id();
            t.string("owner").limit(32);
            t.integer("balance").default(0);
            t.integer("hits").default(0);
            t.lock_version();
            t.timestamps();
        });
        s.create_table("settings", |t| {
            t.id();
            t.string("name").limit(32);
            t.integer("hits").default(0);
            t.unique("name");
        });
    }
}

pub async fn migrate(db: &Db) {
    let all = Migrations::new().add(20260101000001, "create_tables", CreateTables);
    Migrator::new(db, all).up().await.expect("migrate");
}

#[model(timestamps)]
pub struct Account {
    pub id: Id<Account>,
    pub owner: String,
    #[column(default)]
    pub balance: i32,
    #[column(default)]
    pub hits: i32,
    #[lock_version]
    pub lock_version: i32,
}

#[model]
pub struct Setting {
    pub id: Id<Setting>,
    pub name: String,
    #[column(default)]
    pub hits: i32,
}
