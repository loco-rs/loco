//! Nullrel steps NR01..NR08. Every step is portable. Each reports its results and the statements the pool received
//! (table-qualified tail from the first ` FROM ` / ` WHERE `), so "no query is sent" is compared too.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Mutex, OnceLock};

use loco_orm::prelude::*;
use loco_orm::{Dialect, Model};
use serde_json::{json, Value};

use crate::schema::Thing;

pub static URL: OnceLock<String> = OnceLock::new();

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("NR01", |db| Box::pin(nr01(db))),
    ("NR02", |db| Box::pin(nr02(db))),
    ("NR03", |db| Box::pin(nr03(db))),
    ("NR04", |db| Box::pin(nr04(db))),
    ("NR05", |db| Box::pin(nr05(db))),
    ("NR06", |db| Box::pin(nr06(db))),
    ("NR07", |db| Box::pin(nr07(db))),
    ("NR08", |db| Box::pin(nr08(db))),
];

static SQL: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub fn install(db: &Db) {
    db.on_statement(|e| {
        let sql = e.sql();
        if sql.starts_with("SELECT ")
            || sql.starts_with("UPDATE ")
            || sql.starts_with("DELETE ")
            || sql.starts_with("INSERT ")
        {
            SQL.lock().unwrap().push(sql.to_owned());
        }
    });
}

/// Loco lists the columns where Rails writes `"t".*`, and reads rows back with RETURNING: compare from ` FROM `.
fn tail(sql: &str) -> String {
    let sql = sql.split(" RETURNING ").next().unwrap_or(sql);
    if sql.starts_with("SELECT ") {
        sql.find(" FROM ")
            .map_or_else(|| sql.to_owned(), |at| sql[at..].to_owned())
    } else {
        sql.to_owned()
    }
}

fn sent() -> Value {
    let all: Vec<String> = std::mem::take(&mut *SQL.lock().unwrap());
    json!(all.iter().map(|s| tail(s)).collect::<Vec<_>>())
}

fn none() -> Query<Thing, <Thing as Model>::QueryScope, <Thing as Model>::DefaultLoads> {
    Thing::none()
}

fn ids(rows: &[Thing]) -> Vec<i64> {
    rows.iter().map(|t| t.id.into_inner()).collect()
}

/// NR01: reads through `none` send nothing and answer the empty values.
async fn nr01(db: &Db) -> Value {
    let all = ids(&none().all(db).await.unwrap());
    let count = none().count(db).await.unwrap();
    let sum = none().sum(Thing::qty, db).await.unwrap().unwrap_or(0);
    let average = none().average(Thing::qty, db).await.unwrap();
    let minimum = none().minimum(Thing::qty, db).await.unwrap();
    let maximum = none().maximum(Thing::qty, db).await.unwrap();
    let pluck = none().select(Thing::name).all(db).await.unwrap();
    let id_list: Vec<i64> = none()
        .ids(db)
        .await
        .unwrap()
        .iter()
        .map(|i| i.into_inner())
        .collect();
    let exists = none().exists(db).await.unwrap();
    let first = none().first(db).await.unwrap().map(|t| t.id.into_inner());
    let last = none().last(db).await.unwrap().map(|t| t.id.into_inner());
    json!({"all": all, "count": count, "sum": sum, "average": average, "minimum": minimum, "maximum": maximum,
           "pluck": pluck, "ids": id_list, "exists": exists, "first": first, "last": last, "sent": sent()})
}

/// NR02: chaining on `none` keeps it empty and sends nothing.
async fn nr02(db: &Db) -> Value {
    let a = none()
        .filter(Thing::qty.eq(3))
        .order_by(Thing::id)
        .limit(1)
        .all(db)
        .await
        .unwrap();
    let b = none().offset(1).distinct().all(db).await.unwrap();
    let c = none().filter(Thing::name.eq("a")).count(db).await.unwrap();
    let d = none()
        .select((Thing::id, Thing::name))
        .all(db)
        .await
        .unwrap();
    json!({"where_order_limit": ids(&a), "offset_distinct": ids(&b), "where_count": c, "select_pairs": d.len(), "sent": sent()})
}

/// NR03: `or` with `none` is the other side.
async fn nr03(db: &Db) -> Value {
    let left = none()
        .or(Thing::filter(Thing::qty.eq(3)))
        .order_by(Thing::id)
        .all(db)
        .await
        .unwrap();
    let right = Thing::filter(Thing::qty.eq(3))
        .or(none())
        .order_by(Thing::id)
        .all(db)
        .await
        .unwrap();
    let both = none().or(none()).all(db).await.unwrap();
    json!({"none_or_where": ids(&left), "where_or_none": ids(&right), "none_or_none": ids(&both), "sent": sent()})
}

/// NR04: writes through `none` change nothing and send nothing.
async fn nr04(db: &Db) -> Value {
    let updated = none()
        .change()
        .qty(9)
        .no_touch()
        .update_all(db)
        .await
        .unwrap();
    let deleted = none().delete_all(db).await.unwrap();
    let touched = none().change().touch_all(None, db).await.unwrap();
    json!({"update_all": updated, "delete_all": deleted, "touch_all": touched, "sent": sent()})
}

/// NR05: `where(id: [])` is `1=0` (a query IS sent); its negation matches every row.
async fn nr05(db: &Db) -> Value {
    let d = db.dialect();
    let empty = Thing::filter(Thing::id.in_list(Vec::<Id<Thing>>::new()));
    let not_empty = Thing::filter(Thing::id.not_in_list(Vec::<Id<Thing>>::new()));
    let sql = json!([
        tail(&empty.to_sql_inline(d).unwrap()),
        tail(&not_empty.to_sql_inline(d).unwrap())
    ]);
    let n_empty = empty.count(db).await.unwrap();
    let n_not = not_empty.count(db).await.unwrap();
    json!({"to_sql": sql, "empty": n_empty, "not_empty": n_not, "sent": sent()})
}

/// NR06: `IN` lists with NULL, one value, many.
async fn nr06(db: &Db) -> Value {
    let d = db.dialect();
    let one = Thing::filter(Thing::qty.in_list([3]));
    let many = Thing::filter(Thing::qty.in_list([1, 2, 3]));
    let nulls = Thing::filter(Thing::qty.in_list_nullable([Some(1), None]));
    let sql = json!([
        tail(&one.to_sql_inline(d).unwrap()),
        tail(&many.to_sql_inline(d).unwrap()),
        tail(&nulls.to_sql_inline(d).unwrap())
    ]);
    let (a, b, c) = (
        one.count(db).await.unwrap(),
        many.count(db).await.unwrap(),
        nulls.count(db).await.unwrap(),
    );
    json!({"to_sql": sql, "counts": [a, b, c], "sent": sent(), "dialect_pg": d == Dialect::Postgres})
}

/// NR07: grouped counts and pluck of pairs through `none`.
async fn nr07(db: &Db) -> Value {
    let pairs = none()
        .select((Thing::name, Thing::qty))
        .all(db)
        .await
        .unwrap();
    let grouped = none()
        .group_by(Thing::qty)
        .select((Thing::qty, loco_orm::sql::count()))
        .all(db)
        .await
        .unwrap();
    json!({"pairs": pairs.len(), "grouped": grouped.len(), "sent": sent()})
}

/// NR08: the table.
async fn nr08(db: &Db) -> Value {
    let rows = Thing::query().order_by(Thing::id).all(db).await.unwrap();
    json!(rows
        .iter()
        .map(|t| json!([t.id.into_inner(), t.name, t.qty]))
        .collect::<Vec<_>>())
}
