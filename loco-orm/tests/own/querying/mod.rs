//! Query behaviour that no ported Rails test covers. `SQLite`, and PostgreSQL when `ORM_PG_URL` is set.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

#[allow(
    clippy::duplicate_mod,
    reason = "each area is mounted alone in the conformance crate"
)]
#[path = "../support.rs"]
mod support;

mod array_values;
mod asked;
mod background;
mod based;
mod binds;
mod blank;
mod bool_enum;
mod bulk;
mod cached;
mod catalog;
mod copied;
mod counted;
mod events;
mod family;
mod fits;
mod fixture_folder;
mod fixture_types;
mod functions;
mod held;
mod in_place;
mod included;
mod infinite;
mod inspected;
mod inverse;
mod joined;
mod keyed;
mod leaving;
mod linking;
mod listed;
mod listed_columns;
mod literal_values;
mod long;
mod masked;
mod morphs;
mod moved;
mod narrowed;
mod operators;
mod owned;
mod pg_json;
mod pointed;
mod quoted;
mod ranges;
mod refused_values;
mod removed;
mod repeated;
mod replaced;
mod retry;
mod scoped;
mod select;
mod shown;
mod sized;
mod strict;
mod summed;
mod taken_off;
mod tallied;
mod text;
mod threads;
mod typed;
mod unique_and_deleted;
mod unlinked;
mod unprepared;
mod untyped_input;
mod wire;
mod years;

use loco_orm::prelude::*;
use loco_orm::Dialect;

use support::{common, run, targets};

#[model(table_name = "shops")]
#[has_many(items: Item)]
pub struct Shop {
    pub id: Id<Shop>,
    pub name: String,
    pub rank: i64,
}

#[model(table_name = "items")]
#[belongs_to(shop: Shop)]
pub struct Item {
    pub id: Id<Item>,
    pub shop_id: Id<Shop>,
    pub name: String,
}

/// Each database under test, with two shops: `North` (rank 1) sells tea and coffee, `South` (rank -2) a mug.
async fn shops(name: &str) -> Vec<Db> {
    let mut out = Vec::new();
    for options in targets(name).await {
        let db = Db::connect_with(options).await.unwrap();
        let key = if db.dialect() == Dialect::Postgres {
            "bigserial PRIMARY KEY"
        } else {
            "INTEGER PRIMARY KEY"
        };
        run(
            &db,
            &format!("CREATE TABLE shops (id {key}, name text NOT NULL, rank bigint NOT NULL)"),
        )
        .await;
        run(
            &db,
            &format!("CREATE TABLE items (id {key}, shop_id bigint NOT NULL, name text NOT NULL)"),
        )
        .await;
        run(
            &db,
            "INSERT INTO shops (name, rank) VALUES ('North', 1), ('South', -2)",
        )
        .await;
        run(
            &db,
            "INSERT INTO items (shop_id, name) VALUES (1, 'Tea'), (1, 'Coffee'), (2, 'Mug')",
        )
        .await;
        out.push(db);
    }
    out
}
