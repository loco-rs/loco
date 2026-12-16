//! Migrations and models, written from the guide alone.

use std::sync::Mutex;

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateTxn;

impl Change for CreateTxn {
    fn change(&self, s: &mut Schema) {
        s.create_table("accounts", |t| {
            t.id();
            t.string("name").limit(32);
            t.integer("balance").default(0);
            t.timestamp("created_at");
            t.timestamp("updated_at");
            t.unique("name");
        });
        s.create_table("journal", |t| {
            t.id();
            t.big_integer("account_id");
            t.integer("delta");
            t.string("memo").limit(32);
            t.foreign_key("account_id", "accounts", "id");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_txn", CreateTxn),
    )
    .up()
    .await
    .expect("migrate");
}

static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub fn log(event: String) {
    LOG.lock().unwrap().push(event);
}

pub fn take_log() -> Vec<String> {
    std::mem::take(&mut *LOG.lock().unwrap())
}

#[model(callbacks, table_name = "accounts")]
pub struct Account {
    pub id: Id<Account>,
    pub name: String,
    #[column(default)]
    pub balance: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Callbacks for Account {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .after_commit(|a, _| log(format!("commit1:{}", a.name)))
            .after_commit(|a, _| log(format!("commit2:{}", a.name)))
            .after_rollback(|a, _| log(format!("rollback:{}", a.name)));
    }
}

#[model(table_name = "journal")]
pub struct Journal {
    pub id: Id<Journal>,
    pub account_id: Id<Account>,
    pub delta: i32,
    pub memo: String,
}
