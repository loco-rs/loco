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

        s.create_table("periods", |t| {
            t.id();
            t.big_integer("book_id");
            t.date("starts_on");
            t.date("ends_on");
            t.string("status").limit(8).default("open");
            t.timestamp("closed_at").null();
            t.unique(&["book_id", "starts_on"][..])
                .name("ux_periods_start");
            t.foreign_key("book_id", "books", "id");
            t.check("chk_periods_status", "status IN ('open','closed')");
        });
        s.create_table("journals", |t| {
            t.id();
            t.big_integer("book_id");
            t.big_integer("period_id");
            t.string("external_ref").limit(64).null();
            t.string("description").limit(255);
            t.date("effective_date");
            t.string("status").limit(8).default("posted");
            t.timestamp("posted_at").null();
            t.big_integer("reverses_id").null();
            t.timestamp("created_at");
            t.unique(&["book_id", "external_ref"][..])
                .name("ux_journals_ref");
            t.unique("reverses_id");
            t.foreign_key("book_id", "books", "id");
            t.foreign_key("period_id", "periods", "id");
            t.foreign_key("reverses_id", "journals", "id");
            t.check("chk_journals_status", "status IN ('pending','posted')");
        });
        s.create_table("entries", |t| {
            t.id();
            t.big_integer("journal_id");
            t.small_integer("line_no");
            t.big_integer("account_id");
            t.decimal("amount", 20, 4);
            t.char("currency", 3);
            t.string("memo").limit(255).null();
            t.unique(&["journal_id", "line_no"][..])
                .name("ux_entries_line");
            t.foreign_key("journal_id", "journals", "id");
            t.foreign_key("account_id", "accounts", "id");
            t.check("chk_entries_amount", "amount <> 0");
        });
        s.create_table("holds", |t| {
            t.id();
            t.string("reference").limit(64);
            t.big_integer("account_id");
            t.decimal("amount", 20, 4);
            t.string("status").limit(10).default("active");
            t.timestamp("expires_at");
            t.big_integer("journal_id").null();
            t.timestamps();
            t.unique("reference");
            t.foreign_key("account_id", "accounts", "id");
            t.check("chk_holds_amount", "amount > 0");
            t.check(
                "chk_holds_status",
                "status IN ('active','captured','released','expired')",
            );
        });
        s.create_table("balance_snapshots", |t| {
            t.big_integer("account_id");
            t.date("as_of");
            t.decimal("balance", 20, 4);
            t.integer("entries_count");
            t.primary_key(&["account_id", "as_of"][..]);
            t.foreign_key("account_id", "accounts", "id");
        });
        s.create_table("exchange_rates", |t| {
            t.char("base", 3);
            t.char("quote", 3);
            t.date("as_of");
            t.decimal("rate", 18, 8);
            t.primary_key(&["base", "quote", "as_of"][..]);
            t.check("chk_rates_rate", "rate > 0");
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
    pub currency: String,
    pub parent_id: Option<i64>,
    pub is_header: bool,
    pub allow_negative: bool,
    pub overdraft_group: Option<String>,
    pub balance: Decimal,
    pub entries_count: i32,
    #[lock_version]
    pub lock_version: i32,
    pub closed_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct Period {
    pub id: Id<Period>,
    pub book_id: i64,
    pub starts_on: Date,
    pub ends_on: Date,
    pub status: String,
    pub closed_at: Option<Timestamp>,
}

#[model]
pub struct Journal {
    pub id: Id<Journal>,
    pub book_id: i64,
    pub period_id: i64,
    pub external_ref: Option<String>,
    pub description: String,
    pub effective_date: Date,
    pub status: String,
    pub posted_at: Option<Timestamp>,
    pub reverses_id: Option<i64>,
    pub created_at: Timestamp,
}

#[model]
pub struct Entry {
    pub id: Id<Entry>,
    pub journal_id: i64,
    pub line_no: i16,
    pub account_id: i64,
    pub amount: Decimal,
    pub currency: String,
}

#[model]
pub struct Hold {
    pub id: Id<Hold>,
    pub reference: String,
    pub account_id: i64,
    pub amount: Decimal,
    pub status: String,
    pub expires_at: Timestamp,
    pub journal_id: Option<i64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(primary_key = (account_id, as_of))]
pub struct BalanceSnapshot {
    pub account_id: i64,
    pub as_of: Date,
    pub balance: Decimal,
    pub entries_count: i32,
}

#[model(primary_key = (base, quote, as_of))]
pub struct ExchangeRate {
    pub base: String,
    pub quote: String,
    pub as_of: Date,
    pub rate: Decimal,
}

#[model]
pub struct Currency {
    #[primary_key]
    pub code: String,
    pub name: String,
    pub minor_units: i16,
}
