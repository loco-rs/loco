//! Ordersx steps OR01..OR06. Every step is portable and returns book ids in the order read.

use std::future::Future;
use std::pin::Pin;
use std::sync::OnceLock;

use loco_orm::expr::{length, lower};
use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::{Author, Book, Log};

pub static URL: OnceLock<String> = OnceLock::new();

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("OR01", |db| Box::pin(or01(db))),
    ("OR02", |db| Box::pin(or02(db))),
    ("OR03", |db| Box::pin(or03(db))),
    ("OR04", |db| Box::pin(or04(db))),
    ("OR05", |db| Box::pin(or05(db))),
    ("OR06", |db| Box::pin(or06(db))),
];

pub fn install(_db: &Db) {}

/// The ids a query reads, in the order the query gives.
macro_rules! ids {
    ($q:expr, $db:expr) => {{
        let v: Vec<i64> = $q.select(Book::id.raw()).all($db).await.unwrap();
        v
    }};
}

/// OR01: `nulls_first` and `nulls_last`.
async fn or01(db: &Db) -> Value {
    json!({
        "year_first": ids!(Book::query().order_by(Book::year.asc().nulls_first()).order_by(Book::id), db),
        "year_last": ids!(Book::query().order_by(Book::year.asc().nulls_last()).order_by(Book::id), db),
        "desc_first": ids!(Book::query().order_by(Book::year.desc().nulls_first()).order_by(Book::id), db),
        "desc_last": ids!(Book::query().order_by(Book::year.desc().nulls_last()).order_by(Book::id), db),
        "label_last": ids!(Book::query().order_by(Book::label.asc().nulls_last()).order_by(Book::id.desc()), db),
    })
}

/// OR02: several columns, each with its direction.
async fn or02(db: &Db) -> Value {
    json!({
        "year_desc_title": ids!(Book::query().order_by(Book::year.desc().nulls_last()).order_by(Book::title.asc()).order_by(Book::id), db),
        "mixed": ids!(Book::query().order_by((Book::label.asc().nulls_first(), Book::title.desc())).order_by(Book::id), db),
        "reordered": ids!(Book::query().order_by(Book::year).reorder((Book::title.desc(), Book::id)), db),
    })
}

/// OR03: order by a column of the joined table.
async fn or03(db: &Db) -> Value {
    json!({
        "author_desc": ids!(Book::query().join(Book::author).order_by(Author::name.desc()).order_by(Book::id), db),
        "author_asc": ids!(Book::query().join(Book::author).order_by(Author::name.asc()).order_by(Book::id.desc()), db),
        "author_then_year": ids!(Book::query().join(Book::author).order_by(Author::id.desc()).order_by(Book::year.asc().nulls_last()).order_by(Book::id), db),
    })
}

/// OR04: `in_order_of`, a nil among the values, with and without the filter.
async fn or04(db: &Db) -> Value {
    json!({
        "filtered": ids!(Book::query().in_order_of(Book::label, [Some("old"), None, Some("new")]).order_by(Book::id), db),
        "unfiltered": ids!(Book::query().in_order_of_unfiltered(Book::label, [Some("old"), None, Some("new")]).order_by(Book::id), db),
        "no_nil": ids!(Book::query().in_order_of(Book::label, [Some("rare"), Some("new")]).order_by(Book::id), db),
        "unfiltered_one": ids!(Book::query().in_order_of_unfiltered(Book::label, [Some("rare")]).order_by(Book::id), db),
        "years": ids!(Book::query().in_order_of(Book::year, [Some(2000), Some(1980)]).order_by(Book::id), db),
    })
}

/// OR05: `reverse_order`.
async fn or05(db: &Db) -> Value {
    let keyless = Log::query()
        .reverse_order()
        .select(Log::name)
        .all(db)
        .await
        .map_err(|e| matches!(e, loco_orm::Error::IrreversibleOrder { .. }));
    let ordered_keyless: Vec<String> = Log::query()
        .order_by(Log::name)
        .reverse_order()
        .select(Log::name)
        .all(db)
        .await
        .unwrap();
    json!({
        "terms": ids!(Book::query().order_by(Book::year).order_by(Book::title.desc()).reverse_order(), db),
        "nulls": ids!(Book::query().order_by(Book::year.asc().nulls_first()).order_by(Book::id).reverse_order(), db),
        "no_order": ids!(Book::query().reverse_order(), db),
        "twice": ids!(Book::query().order_by(Book::year.desc()).order_by(Book::id).reverse_order().reverse_order(), db),
        "keyless": match keyless { Ok(v) => json!(v), Err(irreversible) => json!({"irreversible": irreversible}) },
        "keyless_ordered": ordered_keyless,
    })
}

/// OR06: order by a function.
async fn or06(db: &Db) -> Value {
    json!({
        "lower": ids!(Book::query().order_by(lower(Book::title)).order_by(Book::id), db),
        "plain": ids!(Book::query().order_by(Book::title).order_by(Book::id), db),
        "length_desc": ids!(Book::query().order_by(length(Book::title).desc()).order_by(Book::id), db),
        "lower_desc_reversed": ids!(Book::query().order_by(lower(Book::title).desc()).reverse_order(), db),
    })
}
