//! Cpkx2 steps D01..D09 (D2904).

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use loco_orm::sql::*;
use serde_json::{json, Value};

use crate::schema::{Book, Order, Review, Ticket};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! {
    "D01" => d01, "D02" => d02, "D03" => d03, "D04" => d04, "D05" => d05,
    "D06" => d06, "D07" => d07, "D08" => d08, "D09" => d09, "D10" => d10,
}

fn okey(o: &Order) -> Value {
    json!([o.shop_id, o.id])
}
fn tkey(t: &Ticket) -> Value {
    json!([t.region_id, t.shop_id, t.id])
}

/// D01 `where(cpk => tuples)`: several tuples, `where.not`, and `exists?` with a tuple.
async fn d01(db: &Db) -> Value {
    let q = || Order::query().filter_keys([(1, 2), (2, 1), (3, 1), (9, 9)]);
    let hit = q()
        .order((Order::shop_id, Order::id))
        .all(db)
        .await
        .unwrap();
    let not = q().invert_where().count(db).await.unwrap();
    json!({"hit": hit.iter().map(okey).collect::<Vec<_>>(), "not": not,
           "yes": Order::query().contains((1, 2), db).await.unwrap(),
           "no": Order::query().contains((9, 9), db).await.unwrap()})
}

/// D02 `find_each` and `in_batches` walk the composite key in order.
async fn d02(db: &Db) -> Value {
    let mut seen = Vec::new();
    Order::query()
        .batch_size(4)
        .find_each(db, async |o| {
            seen.push(okey(&o));
            Ok(())
        })
        .await
        .unwrap();
    let mut sizes = Vec::new();
    Order::query()
        .batch_size(4)
        .in_batches()
        .each(db, async |b| {
            sizes.push(b.len());
            Ok(())
        })
        .await
        .unwrap();
    json!({"seen": seen, "sizes": sizes})
}

/// D03 writes through a composite foreign key: `order.books.create` sets both columns.
async fn d03(db: &Db) -> Value {
    let o = Order::find((3, 1), db).await.unwrap();
    let made = o
        .assoc(Order::books)
        .create(
            Book::new()
                .set(Book::author_id, 20)
                .set(Book::id, 1)
                .set(Book::title, "N"),
            db,
        )
        .await
        .unwrap();
    let again = Book::find((20, 1), db).await.unwrap();
    json!({"made": [made.shop_id, made.order_id], "stored": [again.shop_id, again.order_id],
           "books": o.related(Order::books).count(db).await.unwrap()})
}

/// D04 a three-column key: find, update, `ids`, destroy.
async fn d04(db: &Db) -> Value {
    let t = Ticket::find((1, 1, 2), db).await.unwrap();
    t.change()
        .set(Ticket::status, "done")
        .set(Ticket::qty, 9)
        .update(db)
        .await
        .unwrap();
    let after = Ticket::find((1, 1, 2), db).await.unwrap();
    let ids = Ticket::query()
        .order((Ticket::region_id, Ticket::shop_id, Ticket::id))
        .ids(db)
        .await
        .unwrap();
    Ticket::find((2, 2, 5), db)
        .await
        .unwrap()
        .destroy(db)
        .await
        .unwrap();
    let left = Ticket::query()
        .order((Ticket::region_id, Ticket::shop_id, Ticket::id))
        .all(db)
        .await
        .unwrap();
    json!({"after": [after.status, after.qty], "ids": ids.len(), "left": left.iter().map(tkey).collect::<Vec<_>>()})
}

/// D05 has_many through over composite foreign keys: reads, counts, a preload.
async fn d05(db: &Db) -> Value {
    let o = Order::find((1, 1), db).await.unwrap();
    let stars: Vec<i32> = o
        .related(Order::reviews)
        .order(Review::id)
        .select(Review::stars)
        .all(db)
        .await
        .unwrap();
    let count = o.related(Order::reviews).count(db).await.unwrap();
    let loaded = Order::query()
        .includes(Order::books)
        .order((Order::shop_id, Order::id))
        .all(db)
        .await
        .unwrap();
    let per: Vec<usize> = loaded.iter().map(|o| o.books().len()).collect();
    let b = Book::find((10, 1), db).await.unwrap();
    json!({"stars": stars, "count": count, "books_per_order": per, "reviews_of_10_1": b.related(Book::reviews).count(db).await.unwrap()})
}

/// D06 `delete_by` / `destroy_by` with a tuple condition.
async fn d06(db: &Db) -> Value {
    let n = Order::query()
        .filter_keys([(2, 1), (2, 2)])
        .delete_all(db)
        .await
        .unwrap();
    let left: Vec<Value> = Order::query()
        .order((Order::shop_id, Order::id))
        .all(db)
        .await
        .unwrap()
        .iter()
        .map(okey)
        .collect();
    json!({"deleted": n, "left": left})
}

/// D07 `update_columns` style writes by key, then a reload.
async fn d07(db: &Db) -> Value {
    let o = Order::find((1, 3), db).await.unwrap();
    Order::query()
        .filter_keys([(1, 3)])
        .change()
        .set(Order::total, 77)
        .update_all(db)
        .await
        .unwrap();
    let stale = o.total;
    let fresh = Order::find((1, 3), db).await.unwrap();
    json!({"stale": stale, "fresh": fresh.total})
}

/// D08 `find_or_create_by` on a composite key: found, then created.
async fn d08(db: &Db) -> Value {
    let (found, made_found) = Order::query()
        .find_or_create_by(
            Order::shop_id.eq(1) & Order::id.eq(1),
            Order::new()
                .set(Order::shop_id, 1)
                .set(Order::id, 1)
                .set(Order::status, "x")
                .set(Order::total, 0),
            db,
        )
        .await
        .unwrap();
    let (created, made_created) = Order::query()
        .find_or_create_by(
            Order::shop_id.eq(7) & Order::id.eq(7),
            Order::new()
                .set(Order::shop_id, 7)
                .set(Order::id, 7)
                .set(Order::status, "fresh")
                .set(Order::total, 7),
            db,
        )
        .await
        .unwrap();
    json!({"found": [okey(&found), made_found], "created": [okey(&created), created.status, made_created]})
}

/// D09 pluck, maximum, ordering and grouping over a composite key.
async fn d09(db: &Db) -> Value {
    let rows: Vec<(i64, i64)> = Order::query()
        .order((Order::shop_id.desc(), Order::id.desc()))
        .select((Order::shop_id, Order::id))
        .all(db)
        .await
        .unwrap();
    let max = Order::query().maximum(Order::id, db).await.unwrap();
    let by_shop: Vec<(i64, i64)> = Order::query()
        .group(Order::shop_id)
        .order(Order::shop_id)
        .select((Order::shop_id, count()))
        .all(db)
        .await
        .unwrap();
    let tickets: Vec<(i64, i64)> = Ticket::query()
        .group(Ticket::region_id)
        .order(Ticket::region_id)
        .select((Ticket::region_id, count()))
        .all(db)
        .await
        .unwrap();
    json!({"rows": rows, "max": max, "by_shop": by_shop, "tickets": tickets})
}

/// D10 `book.order = order` writes both foreign-key columns; a missing key is not found.
async fn d10(db: &Db) -> Value {
    let book = Book::find((10, 1), db).await.unwrap();
    let order = Order::find((3, 1), db).await.unwrap();
    book.assoc(Book::order).set(&order, db).await.unwrap();
    let moved = Book::find((10, 1), db).await.unwrap();
    let missing = match Order::find((9, 9), db).await {
        Ok(_) => Value::Null,
        Err(e) => json!(e.label()),
    };
    json!({"moved": [moved.shop_id, moved.order_id], "missing": missing,
           "of_3_1": Book::query().filter(Book::shop_id.eq(3) & Book::order_id.eq(1)).count(db).await.unwrap()})
}
