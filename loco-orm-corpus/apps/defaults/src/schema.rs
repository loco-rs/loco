//! Schema (raw DDL: one table with database defaults, a default function and a generated column) and models.

use std::sync::atomic::{AtomicI64, Ordering};

use loco_orm::prelude::*;
use loco_orm::{raw, Dialect};

pub async fn migrate(db: &Db) {
    let ddl = match db.dialect() {
        Dialect::Sqlite => {
            "CREATE TABLE items (id INTEGER PRIMARY KEY, name varchar(20), qty integer DEFAULT 5, \
             status varchar(10) DEFAULT 'new', note text DEFAULT NULL, \
             token varchar(36) DEFAULT (lower(hex(randomblob(16)))), \
             stamped_at timestamp DEFAULT CURRENT_TIMESTAMP, \
             total integer GENERATED ALWAYS AS (qty * 2) VIRTUAL)"
        }
        _ => {
            "CREATE TABLE items (id bigserial PRIMARY KEY, name varchar(20), qty integer DEFAULT 5, \
             status varchar(10) DEFAULT 'new', note text DEFAULT NULL, \
             token uuid DEFAULT gen_random_uuid(), \
             stamped_at timestamp DEFAULT CURRENT_TIMESTAMP, \
             total integer GENERATED ALWAYS AS (qty * 2) STORED)"
        }
    };
    raw::execute(ddl).run().on(db).await.expect("create items");
}

pub static TICKETS: AtomicI64 = AtomicI64::new(0);

/// `attribute :ticket, default: -> { "T#{n += 1}" }`
fn next_ticket() -> String {
    format!("T{}", TICKETS.fetch_add(1, Ordering::Relaxed) + 1)
}

fn red() -> String {
    "red".to_owned()
}

#[model(table_name = "items")]
pub struct Item {
    pub id: Id<Item>,
    pub name: Option<String>,
    #[column(default, initial = five)]
    pub qty: Option<i32>,
    #[column(default, initial = new_status)]
    pub status: Option<String>,
    #[column(default)]
    pub note: Option<String>,
    #[column(default)]
    pub token: Option<Uuid>,
    #[column(default)]
    pub stamped_at: Option<NaiveDateTime>,
    #[column(generated)]
    pub total: Option<i32>,
    #[transient]
    #[column(initial = red)]
    pub color: String,
    #[transient]
    #[column(initial = next_ticket)]
    pub ticket: String,
}

/// The schema's own defaults, written where Rails reads them from the table.
fn five() -> i32 {
    5
}

fn new_status() -> String {
    "new".to_owned()
}

fn ten() -> i32 {
    10
}

/// `attribute :qty, :integer, default: 10` over the same table.
#[model(table_name = "items")]
pub struct BigItem {
    pub id: Id<BigItem>,
    pub name: Option<String>,
    #[column(default, initial = ten)]
    pub qty: Option<i32>,
    #[column(default, initial = new_status)]
    pub status: Option<String>,
    #[column(generated)]
    pub total: Option<i32>,
}
