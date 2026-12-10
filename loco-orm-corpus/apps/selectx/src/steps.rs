//! Selectx steps SX01..SX06. SX04 is PostgreSQL only: SQLite answers `{"unsupported":true}`.

use std::future::Future;
use std::pin::Pin;
use std::sync::OnceLock;

use loco_orm::expr::{count, sum, upper};
use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::{Author, Book, Line};

pub static URL: OnceLock<String> = OnceLock::new();

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("SX01", |db| Box::pin(sx01(db))),
    ("SX02", |db| Box::pin(sx02(db))),
    ("SX03", |db| Box::pin(sx03(db))),
    ("SX04", |db| Box::pin(sx04(db))),
    ("SX05", |db| Box::pin(sx05(db))),
    ("SX06", |db| Box::pin(sx06(db))),
    ("SX07", |db| Box::pin(sx07(db))),
    ("SX08", |db| Box::pin(sx08(db))),
    ("SX09", |db| Box::pin(sx09(db))),
];

pub fn install(_db: &Db) {}

fn dec(v: Decimal) -> String {
    format!("{v:.2}")
}

/// The `/* .. */` comments of a statement, in order.
fn comments(sql: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = sql;
    while let Some(i) = rest.find("/*") {
        let Some(j) = rest[i..].find("*/") else { break };
        out.push(rest[i..i + j + 2].to_owned());
        rest = &rest[i + j + 2..];
    }
    out
}

/// SX01: aliases read back as attributes.
async fn sx01(db: &Db) -> Value {
    let rows: Vec<(String, Decimal, String)> = Book::query()
        .order_by(Book::id)
        .select((
            Book::title,
            (Book::price * Book::pages).as_(Line::total),
            upper(Book::title).as_(Line::shout),
        ))
        .all(db)
        .await
        .unwrap();
    let grouped: Vec<(Id<Author>, i64, Option<i64>)> = Book::query()
        .group_by(Book::author_id)
        .select((
            Book::author_id,
            count().as_(Line::n),
            sum(Book::pages).as_(Line::pages_sum),
        ))
        .order_by(Book::author_id)
        .all(db)
        .await
        .unwrap();
    json!({
        "rows": rows.iter().map(|(t, v, s)| json!([t, dec(*v), s])).collect::<Vec<_>>(),
        "grouped": grouped.iter().map(|(a, n, p)| json!([a.get(), n, p])).collect::<Vec<_>>(),
    })
}

/// SX02: select across a join.
async fn sx02(db: &Db) -> Value {
    let rows: Vec<(String, String, i32)> = Book::query()
        .join(Book::author)
        .order_by(Book::id)
        .select((Book::title, Author::name, Author::born))
        .all(db)
        .await
        .unwrap();
    let old: Vec<(String, String)> = Book::query()
        .join(Book::author)
        .filter(Author::born.lt(1986))
        .order_by(Book::id)
        .select((Book::title, Author::name))
        .all(db)
        .await
        .unwrap();
    json!({"rows": rows, "old": old})
}

/// SX03: `from(subquery)`.
async fn sx03(db: &Db) -> Value {
    let inner = || {
        Book::query()
            .filter(Book::pages.gt(60))
            .order_by(Book::price)
            .limit(4)
    };
    let titles: Vec<(i64, String)> = Book::query()
        .from_query(inner())
        .order_by(Book::id)
        .select((Book::id.raw(), Book::title))
        .all(db)
        .await
        .unwrap();
    let n = Book::query().from_query(inner()).count(db).await.unwrap();
    let total = Book::query()
        .from_query(inner())
        .sum(Book::pages, db)
        .await
        .unwrap();
    json!({"titles": titles, "count": n, "pages": total})
}

/// SX04: `DISTINCT ON` (PostgreSQL).
async fn sx04(db: &Db) -> Value {
    if db.dialect() != loco_orm::Dialect::Postgres {
        return json!({"unsupported": true});
    }
    let rows: Vec<(i64, i64, String)> = Book::query()
        .distinct_on(Book::author_id)
        .order_by(Book::author_id)
        .order_by(Book::price.desc())
        .order_by(Book::id)
        .select((Book::id.raw(), Book::author_id.raw(), Book::title))
        .all(db)
        .await
        .unwrap();
    json!(rows)
}

/// SX05: `annotate` and `optimizer_hints`.
async fn sx05(db: &Db) -> Value {
    let q = Book::query()
        .annotate("report: books")
        .annotate("again")
        .annotate("report: books")
        .optimizer_hints("MAX_EXECUTION_TIME(1000)")
        .filter(Book::pages.gt(60))
        .order_by(Book::id);
    let sql = q.clone().to_sql_inline(db.dialect()).unwrap();
    let rows = q.count(db).await.unwrap();
    json!({"comments": comments(&sql), "hint_after_select": sql.contains("SELECT /*+ MAX_EXECUTION_TIME(1000) */"), "rows": rows})
}

/// SX06: `select` with `count`.
async fn sx06(db: &Db) -> Value {
    let label = Book::query()
        .select(Book::label)
        .count_values(db)
        .await
        .unwrap();
    let rows = Book::query().select(Book::label).count(db).await.unwrap();
    let distinct = Book::query()
        .distinct()
        .select(Book::author_id)
        .count(db)
        .await
        .unwrap();
    let distinct_label = Book::query()
        .distinct()
        .select(Book::label)
        .count_values(db)
        .await
        .unwrap();
    let size = Book::query()
        .select((Book::id, Book::title))
        .size(db)
        .await
        .unwrap();
    let limited = Book::query()
        .select(Book::title)
        .limit(3)
        .count(db)
        .await
        .unwrap();
    json!({"size": size, "limited": limited, "label": label, "rows": rows, "distinct_author": distinct, "distinct_label": distinct_label})
}

/// SX07: a partial select reads only what it selected; the rest is `MissingAttributeError`.
async fn sx07(db: &Db) -> Value {
    let row = Book::query()
        .order_by(Book::id)
        .select_partial((Book::title, Book::price))
        .first(db)
        .await
        .unwrap()
        .unwrap();
    let title_only = Book::query()
        .order_by(Book::id)
        .select_partial(Book::title)
        .first(db)
        .await
        .unwrap()
        .unwrap();
    json!({
        "names": row.attribute_names(),
        "has_pages": row.has(Book::pages),
        "has_price": row.has(Book::price),
        "title": row.get(Book::title).unwrap(),
        "missing": row.get(Book::pages).map(|_| ()).map_err(|e| e.to_string()),
        "read_missing": row.read(Book::pages),
        "id_is_nil": title_only.read(Book::id).is_none(),
        "title_only_names": title_only.attribute_names(),
        "price_missing": title_only.get(Book::price).map(|_| ()).map_err(|e| e.to_string()),
    })
}

/// SX08: `reselect` replaces the select list.
async fn sx08(db: &Db) -> Value {
    let ids: Vec<i64> = Book::query()
        .order_by(Book::id)
        .select(Book::title)
        .reselect(Book::id.raw())
        .all(db)
        .await
        .unwrap();
    let pairs: Vec<(i64, String)> = Book::query()
        .order_by(Book::id)
        .select(Book::title)
        .reselect((Book::id.raw(), Book::title))
        .all(db)
        .await
        .unwrap();
    json!({"ids": ids, "pairs": pairs})
}

/// SX09: `distinct` with an `order` on a column that is not selected: sent as written, so PostgreSQL rejects it.
async fn sx09(db: &Db) -> Value {
    let rows: Result<Vec<Option<String>>> = Book::query()
        .distinct()
        .order_by(Book::price)
        .select(Book::label)
        .all(db)
        .await;
    json!({"rows": rows.map(|r| r.len()).map_err(|_| "error")})
}
