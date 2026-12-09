//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::{Account, Book};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[("G01", |db| Box::pin(g01(db)))];

/// G01 chart_of_accounts: depth-first pre-order, siblings by code, roots depth 0.
async fn g01(db: &Db) -> Value {
    let book = Book::filter(Book::slug.eq("acme-us"))
        .first(db)
        .await
        .unwrap()
        .unwrap();
    let rows = Account::filter(Account::book_id.eq(*book.id.get()))
        .order_by(Account::code)
        .all(db)
        .await
        .unwrap();
    let mut out = Vec::new();
    fn walk(rows: &[Account], parent: Option<i64>, depth: u32, out: &mut Vec<Value>) {
        for a in rows.iter().filter(|a| a.parent_id == parent) {
            out.push(json!({"code": a.code, "name": a.name, "kind": a.kind, "depth": depth}));
            walk(rows, Some(*a.id.get()), depth + 1, out);
        }
    }
    walk(&rows, None, 0, &mut out);
    Value::Array(out)
}
