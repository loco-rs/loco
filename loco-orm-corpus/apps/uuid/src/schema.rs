//! Migrations and models: uuid keys the caller supplies; on PostgreSQL `accounts.id` also has
//! the database default.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateUuid;

impl Change for CreateUuid {
    fn change(&self, s: &mut Schema) {
        s.create_table("accounts", |t| {
            t.uuid_id();
            t.string("name").limit(64);
            t.timestamp("created_at");
            t.timestamp("updated_at");
        });
        s.create_table("posts", |t| {
            t.uuid_id();
            t.uuid("account_id");
            t.string("title").limit(64);
            t.timestamp("created_at");
            t.timestamp("updated_at");
            t.foreign_key("accounts").column("account_id");
        });
        s.on(Dialect::Postgres, |s| {
            s.execute("ALTER TABLE accounts ALTER COLUMN id SET DEFAULT gen_random_uuid()");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_uuid", CreateUuid),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
#[has_many(posts: Post)]
pub struct Account {
    #[primary_key]
    #[column(default)]
    pub id: Uuid,
    pub name: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// The same table, ordered by `created_at` for `first` / `last` (Rails `implicit_order_column`).
#[model(table_name = "accounts", implicit_order_column = [created_at])]
pub struct DatedAccount {
    #[primary_key]
    #[column(default)]
    pub id: Uuid,
    pub name: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
#[belongs_to(account: Account)]
pub struct Post {
    #[primary_key]
    pub id: Uuid,
    pub account_id: Uuid,
    pub title: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
