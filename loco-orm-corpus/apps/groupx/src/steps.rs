//! Groupx steps GX01..GX06. Groups are ordered by their key so the hash order is the same.

use std::future::Future;
use std::pin::Pin;
use std::sync::OnceLock;

use loco_orm::expr::{avg, count, count_of, lower, max, min, sum};
use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::{Author, Book, Sale};

pub static URL: OnceLock<String> = OnceLock::new();

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("GX01", |db| Box::pin(gx01(db))),
    ("GX02", |db| Box::pin(gx02(db))),
    ("GX03", |db| Box::pin(gx03(db))),
    ("GX04", |db| Box::pin(gx04(db))),
    ("GX05", |db| Box::pin(gx05(db))),
    ("GX06", |db| Box::pin(gx06(db))),
];

pub fn install(_db: &Db) {}

fn d(v: Option<Decimal>) -> Value {
    v.map_or(Value::Null, |x| json!(format!("{x:.2}")))
}

fn f(v: Option<f64>) -> Value {
    v.map_or(Value::Null, |x| json!(format!("{x:.4}")))
}

/// GX01: join + group + having over a joined table.
async fn gx01(db: &Db) -> Value {
    let pages: Vec<(String, Option<i64>)> = Author::query()
        .join(Author::books)
        .group_by(Author::name)
        .having(sum(Book::pages).gt(400))
        .select((Author::name, sum(Book::pages)))
        .order_by(Author::name)
        .all(db)
        .await
        .unwrap();
    let sold: Vec<(String, Option<i64>)> = Author::query()
        .join(Author::books)
        .join(Book::sales)
        .group_by(Author::name)
        .select((Author::name, sum(Sale::qty)))
        .order_by(Author::name)
        .all(db)
        .await
        .unwrap();
    json!({"pages": pages, "sold": sold})
}

/// GX02: `count` per group.
async fn gx02(db: &Db) -> Value {
    let all: Vec<(String, i64)> = Book::query()
        .group_by(Book::genre)
        .select((Book::genre, count()))
        .order_by(Book::genre)
        .all(db)
        .await
        .unwrap();
    let col: Vec<(String, i64)> = Book::query()
        .group_by(Book::genre)
        .select((Book::genre, count_of(Book::year)))
        .order_by(Book::genre)
        .all(db)
        .await
        .unwrap();
    let joined: Vec<(String, i64)> = Author::query()
        .left_join(Author::books)
        .group_by(Author::name)
        .select((Author::name, count_of(Book::id)))
        .order_by(Author::name)
        .all(db)
        .await
        .unwrap();
    json!({"all": all, "col": col, "joined": joined})
}

/// GX03: aggregates grouped by two columns.
async fn gx03(db: &Db) -> Value {
    let rows: Vec<(String, Option<i32>, Option<i64>, Option<f64>, Option<Decimal>, Option<Decimal>)> =
        Book::query()
            .group_by((Book::genre, Book::year))
            .select((
                Book::genre,
                Book::year,
                sum(Book::pages),
                avg(Book::pages),
                min(Book::price),
                max(Book::price),
            ))
            .order_by((Book::genre, Book::year))
            .all(db)
            .await
            .unwrap();
    json!(rows
        .into_iter()
        .map(|(g, y, s, a, lo, hi)| json!([g, y, s, f(a), d(lo), d(hi)]))
        .collect::<Vec<_>>())
}

/// GX04: having with bind parameters.
async fn gx04(db: &Db) -> Value {
    let min_pages = 300;
    let rows: Vec<(String, i64)> = Book::query()
        .group_by(Book::genre)
        .having(sum(Book::pages).gt(min_pages) & count().ge(2))
        .select((Book::genre, count()))
        .order_by(Book::genre)
        .all(db)
        .await
        .unwrap();
    let priced: Vec<(Id<Author>, Option<Decimal>)> = Book::query()
        .group_by(Book::author_id)
        .having(!min(Book::price).lt(Decimal::new(500, 2)) & max(Book::price).ge(Decimal::from(12)))
        .select((Book::author_id, sum(Book::price)))
        .order_by(Book::author_id)
        .all(db)
        .await
        .unwrap();
    json!({"rows": rows, "priced": priced.into_iter().map(|(a, s)| json!([a.get(), d(s)])).collect::<Vec<_>>()})
}

/// GX05: group by an expression.
async fn gx05(db: &Db) -> Value {
    let decade: Vec<(Option<i32>, i64)> = Book::query()
        .group_by(Book::year / 10)
        .select((Book::year / 10, count()))
        .order_by(Book::year / 10)
        .all(db)
        .await
        .unwrap();
    let genre: Vec<(String, i64, Option<i64>)> = Book::query()
        .group_by(lower(Book::genre))
        .select((lower(Book::genre), count(), sum(Book::pages)))
        .order_by(lower(Book::genre))
        .all(db)
        .await
        .unwrap();
    json!({"decade": decade, "genre": genre})
}

/// GX06: `pluck` over a grouped relation.
async fn gx06(db: &Db) -> Value {
    let rows: Vec<(String, i64, Option<i32>)> = Book::query()
        .group_by(Book::genre)
        .select((Book::genre, count(), max(Book::pages)))
        .order_by(Book::genre)
        .all(db)
        .await
        .unwrap();
    let firsts: Vec<(Id<Author>, Option<i32>)> = Book::query()
        .group_by(Book::author_id)
        .select((Book::author_id, min(Book::year)))
        .order_by(Book::author_id)
        .all(db)
        .await
        .unwrap();
    json!({"rows": rows, "firsts": firsts.into_iter().map(|(a, y)| json!([a.get(), y])).collect::<Vec<_>>()})
}
