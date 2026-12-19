//! Cpk steps C01..C18 (D1866): composite primary keys: find, arrays of keys, tuple conditions,
//! associations over composite foreign keys, update / destroy / reload by key, bulk inserts and
//! upserts, `query_constraints`, `to_param`.

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use loco_orm::sql::*;
use loco_orm::ToParam;
use serde_json::{json, Value};

use crate::schema::{Book, Item, Order};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! {
    "C01" => c01, "C02" => c02, "C03" => c03, "C04" => c04, "C05" => c05, "C06" => c06,
    "C07" => c07, "C08" => c08, "C09" => c09, "C10" => c10, "C11" => c11, "C12" => c12,
    "C13" => c13, "C14" => c14, "C15" => c15, "C16" => c16, "C17" => c17, "C18" => c18,
}

fn okey(o: &Order) -> Value {
    json!([o.shop_id, o.id])
}

fn bkey(b: &Book) -> Value {
    json!([b.author_id, b.id])
}

async fn orders(q: Query<Order>, db: &Db) -> Vec<Value> {
    q.order((Order::shop_id, Order::id))
        .all(db)
        .await
        .unwrap()
        .iter()
        .map(okey)
        .collect()
}

fn pairs(rows: Vec<(i64, i64)>) -> Vec<Value> {
    rows.into_iter().map(|(a, b)| json!([a, b])).collect()
}

async fn books(q: Query<Book>, db: &Db) -> Vec<Value> {
    q.order((Book::author_id, Book::id))
        .all(db)
        .await
        .unwrap()
        .iter()
        .map(bkey)
        .collect()
}

/// C01 find by a composite key.
async fn c01(db: &Db) -> Value {
    let o = Order::find((1, 2), db).await.unwrap();
    json!({"id": [o.shop_id, o.id], "status": o.status, "total": o.total})
}

/// C02 find with an array of keys: request order; a missing one raises.
async fn c02(db: &Db) -> Value {
    let rows = Order::query()
        .find_many([(1, 1), (2, 2), (1, 3)], db)
        .await
        .unwrap();
    let missing = match Order::query().find_many([(1, 1), (9, 9)], db).await {
        Ok(_) => Value::Null,
        Err(e) => json!(e.label()),
    };
    json!({"rows": rows.iter().map(okey).collect::<Vec<_>>(), "missing": missing})
}

/// C03 where on the tuple.
async fn c03(db: &Db) -> Value {
    json!({
        "in": orders(Order::query().filter_keys([(1, 1), (2, 2)]), db).await,
        "not": Order::query().filter_keys([(1, 1)]).invert_where().count(db).await.unwrap(),
    })
}

/// C04 id, to_param and key of a composite-key record; ids.
async fn c04(db: &Db) -> Value {
    let o = Order::find((2, 1), db).await.unwrap();
    let ids = Order::query()
        .order((Order::shop_id, Order::id))
        .ids(db)
        .await
        .unwrap();
    json!({
        "id": [o.shop_id, o.id],
        "param": o.to_param(),
        "key": [o.shop_id, o.id],
        "ids": ids.iter().map(|k| json!([k.0.0, k.0.1])).collect::<Vec<_>>(),
    })
}

/// C05 first and last order by every key column.
async fn c05(db: &Db) -> Value {
    let first = Order::query().first(db).await.unwrap().unwrap();
    let last = Order::query().last(db).await.unwrap().unwrap();
    let first2: Vec<Order> = Order::query().first_n(2, db).await.unwrap();
    json!({"first": okey(&first), "last": okey(&last), "first2": first2.iter().map(okey).collect::<Vec<_>>()})
}

/// C06 has_many over a composite foreign key.
async fn c06(db: &Db) -> Value {
    let o = Order::find((1, 1), db).await.unwrap();
    let other = Order::find((2, 2), db).await.unwrap();
    json!({
        "books": books(o.related(Order::books), db).await,
        "count": o.related(Order::books).count(db).await.unwrap(),
        "other": books(other.related(Order::books), db).await,
    })
}

/// C07 belongs_to over a composite foreign key.
async fn c07(db: &Db) -> Value {
    let b = Book::find((11, 1), db).await.unwrap();
    let order = b.related(Book::order).first(db).await.unwrap().unwrap();
    let last = Book::find((13, 1), db).await.unwrap();
    let last_order = last.related(Book::order).first(db).await.unwrap().unwrap();
    json!({"order": okey(&order), "status": order.status, "last": okey(&last_order)})
}

/// C08 preloading over a composite foreign key.
async fn c08(db: &Db) -> Value {
    let rows = Order::query()
        .includes(Order::books)
        .order((Order::shop_id, Order::id))
        .all(db)
        .await
        .unwrap();
    json!(rows
        .iter()
        .map(|o| {
            let mut ids: Vec<Value> = o.books().iter().map(bkey).collect();
            ids.sort_by_key(ToString::to_string);
            json!([[o.shop_id, o.id], ids])
        })
        .collect::<Vec<_>>())
}

/// C09 joins over a composite foreign key.
async fn c09(db: &Db) -> Value {
    let joined_orders: Vec<(i64, i64)> = Order::query()
        .joins(Order::books)
        .filter(Book::title.eq("C"))
        .order((Order::shop_id, Order::id))
        .select((Order::shop_id, Order::id))
        .all(db)
        .await
        .unwrap();
    let joined_books: Vec<(i64, i64)> = Book::query()
        .joins(Book::order)
        .filter(Order::status.eq("paid"))
        .order((Book::author_id, Book::id))
        .select((Book::author_id, Book::id))
        .all(db)
        .await
        .unwrap();
    json!({"orders": pairs(joined_orders), "books": pairs(joined_books)})
}

/// C10 update by key.
async fn c10(db: &Db) -> Value {
    let o = Order::find((1, 3), db).await.unwrap();
    o.change()
        .set(Order::status, "paid")
        .set(Order::total, 45)
        .update(db)
        .await
        .unwrap();
    let now = Order::find((1, 3), db).await.unwrap();
    json!({
        "now": {"status": now.status, "total": now.total},
        "paid": Order::filter(Order::status.eq("paid")).count(db).await.unwrap(),
    })
}

/// C11 update_all by tuple; reload.
async fn c11(db: &Db) -> Value {
    let n = Order::query()
        .filter_keys([(2, 1)])
        .change()
        .set(Order::total, 80)
        .update_all(db)
        .await
        .unwrap();
    let o = Order::find((2, 1), db).await.unwrap();
    json!({"updated": n, "total": o.reload(db).await.unwrap().total})
}

/// C12 reload after an outside change.
async fn c12(db: &Db) -> Value {
    let o = Order::find((3, 1), db).await.unwrap();
    Order::query()
        .filter(Order::shop_id.eq(3) & Order::id.eq(1))
        .change()
        .set(Order::status, "shipped")
        .update_all(db)
        .await
        .unwrap();
    let stale = o.status.clone();
    json!({"stale": stale, "fresh": o.reload(db).await.unwrap().status})
}

/// C13 destroy by key.
async fn c13(db: &Db) -> Value {
    Book::find((13, 1), db)
        .await
        .unwrap()
        .destroy(db)
        .await
        .unwrap();
    json!({
        "exists": Book::query().contains((13, 1), db).await.unwrap(),
        "count": Book::query().count(db).await.unwrap(),
    })
}

/// C14 dependent delete follows the composite foreign key.
async fn c14(db: &Db) -> Value {
    Order::find((1, 1), db)
        .await
        .unwrap()
        .destroy(db)
        .await
        .unwrap();
    json!({
        "order": Order::query().contains((1, 1), db).await.unwrap(),
        "books": Book::filter(Book::shop_id.eq(1) & Book::order_id.eq(1)).count(db).await.unwrap(),
        "others": Book::query().count(db).await.unwrap(),
    })
}

macro_rules! order_row {
    ($shop:expr, $id:expr, $status:expr, $total:expr) => {
        Order::new()
            .set(Order::shop_id, $shop)
            .set(Order::id, $id)
            .set(Order::status, $status)
            .set(Order::total, $total)
    };
}

/// C15 insert_all: duplicates are skipped.
async fn c15(db: &Db) -> Value {
    Order::upsert_all([
        order_row!(4, 1, "new", 1),
        order_row!(4, 2, "new", 2),
        order_row!(1, 2, "dup", 0),
    ])
    .on_conflict((Order::shop_id, Order::id))
    .ignore()
    .run(db)
    .await
    .unwrap();
    let rows: Vec<(i64, i64, String)> = Order::query()
        .order((Order::shop_id, Order::id))
        .select((Order::shop_id, Order::id, Order::status))
        .all(db)
        .await
        .unwrap();
    json!({"orders": rows})
}

/// C16 upsert_all by the composite key.
async fn c16(db: &Db) -> Value {
    Order::upsert_all([order_row!(1, 2, "refunded", 0), order_row!(5, 1, "new", 5)])
        .on_conflict((Order::shop_id, Order::id))
        .update_all_columns()
        .run(db)
        .await
        .unwrap();
    let rows: Vec<(i64, i64, String, i32)> = Order::filter(Order::shop_id.in_list([1, 5]))
        .order((Order::shop_id, Order::id))
        .select((Order::shop_id, Order::id, Order::status, Order::total))
        .all(db)
        .await
        .unwrap();
    json!({"rows": rows})
}

/// C17 query_constraints: the row is addressed by (shop_id, id).
async fn c17(db: &Db) -> Value {
    let item = Item::find(Id::from(1), db).await.unwrap();
    Item::filter(Item::id.eq(Id::from(1)))
        .change()
        .set(Item::shop_id, 9)
        .update_all(db)
        .await
        .unwrap();
    let _ = item.change().set(Item::name, "changed").update(db).await;
    let now = Item::find(Id::from(1), db).await.unwrap();
    json!({
        "name": now.name,
        "shop": now.shop_id,
        "found": Item::filter(Item::shop_id.eq(1) & Item::id.eq(Id::from(1))).exists(db).await.unwrap(),
    })
}

/// C18 exists?, count, grouped count.
async fn c18(db: &Db) -> Value {
    let by_shop: Vec<(i64, i64)> = Order::query()
        .group(Order::shop_id)
        .order(Order::shop_id)
        .select((Order::shop_id, count()))
        .all(db)
        .await
        .unwrap();
    let by_shop: serde_json::Map<String, Value> = by_shop
        .into_iter()
        .map(|(k, v)| (k.to_string(), json!(v)))
        .collect();
    json!({
        "yes": Order::query().contains((1, 2), db).await.unwrap(),
        "no": Order::query().contains((9, 9), db).await.unwrap(),
        "shop1": Order::filter(Order::shop_id.eq(1)).count(db).await.unwrap(),
        "by_shop": by_shop,
    })
}
