//! Migrations (Loco owns the schema, CONVENTIONS section 7) and the models. Pilot slice:
//! currencies, books, accounts.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateLedger;

impl Change for CreateLedger {
    fn change(&self, s: &mut Schema) {
        s.create_table("currencies", |t| {
            t.char("code", 3).primary_key();
            t.string("name").limit(64);
            t.small_integer("minor_units");
            t.check("chk_currencies_minor_units", "minor_units BETWEEN 0 AND 4");
        });
        s.create_table("books", |t| {
            t.id();
            t.string("slug").limit(32);
            t.string("name").limit(128);
            t.char("base_currency", 3);
            t.timestamps();
            t.unique("slug");
            t.foreign_key("base_currency", "currencies", "code");
        });
        s.create_table("accounts", |t| {
            t.id();
            t.big_integer("book_id");
            t.string("code").limit(32);
            t.string("name").limit(128);
            t.string("kind").limit(16);
            t.char("currency", 3);
            t.big_integer("parent_id").null();
            t.boolean("is_header").default(false);
            t.boolean("allow_negative").default(true);
            t.string("overdraft_group").limit(32).null();
            t.decimal("balance", 20, 4).default(0);
            t.integer("entries_count").default(0);
            t.integer("lock_version").default(0);
            t.timestamp("closed_at").null();
            t.timestamps();
            t.unique(&["book_id", "code"][..]).name("ux_accounts_code");
            t.foreign_key("book_id", "books", "id");
            t.foreign_key("parent_id", "accounts", "id");
            t.foreign_key("currency", "currencies", "code");
            t.check(
                "chk_accounts_kind",
                "kind IN ('asset','liability','equity','revenue','expense')",
            );
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_ledger", CreateLedger),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
pub struct Book {
    pub id: Id<Book>,
    pub slug: String,
    pub name: String,
}

#[model]
pub struct Account {
    pub id: Id<Account>,
    pub book_id: i64,
    pub code: String,
    pub name: String,
    pub kind: String,
    pub parent_id: Option<i64>,
}
