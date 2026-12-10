//! Ordering steps O01..O18 (D1892): `in_order_of`, NULL placement, ordering by a joined column,
//! `reverse_order` (plain, mixed, NULL placement, function orders, no order at all), the implicit order
//! of `first`/`last`, `lower(..)` and `distinct` with an order. Ids come back as numbers in order.

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use loco_orm::sql::*;
use serde_json::{json, Value};

use crate::schema::{Author, Book, Loose};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! {
    "O01" => o01, "O02" => o02, "O03" => o03, "O04" => o04, "O05" => o05, "O06" => o06,
    "O07" => o07, "O08" => o08, "O09" => o09, "O10" => o10, "O11" => o11, "O12" => o12,
    "O13" => o13, "O14" => o14, "O15" => o15, "O16" => o16, "O17" => o17, "O18" => o18,
}

fn nums(ids: Vec<Id<Book>>) -> Vec<i64> {
    ids.into_iter().map(Id::into_inner).collect()
}

async fn ids<S>(q: Query<Book, S>, db: &Db) -> Vec<i64> {
    nums(q.ids(db).await.unwrap())
}

/// O01 `in_order_of` on a string column: only the listed values, in the listed order.
async fn o01(db: &Db) -> Value {
    json!(
        ids(
            Book::query()
                .in_order_of(Book::status, ["published", "draft"])
                .order_by(Book::id),
            db
        )
        .await
    )
}

/// O02 `in_order_of` with nil among the values: the NULL rows have their place in the list.
async fn o02(db: &Db) -> Value {
    json!(
        ids(
            Book::query()
                .in_order_of(Book::format, [Some("ebook"), None, Some("paperback")])
                .order_by(Book::id),
            db
        )
        .await
    )
}

/// O03 `in_order_of(.., filter: false)`: unlisted rows stay and come after.
async fn o03(db: &Db) -> Value {
    json!(
        ids(
            Book::query()
                .in_order_of_unfiltered(Book::status, ["draft", "archived"])
                .order_by(Book::id),
            db
        )
        .await
    )
}

/// O04 `in_order_of` with no values matches no row.
async fn o04(db: &Db) -> Value {
    json!(
        ids(
            Book::query()
                .in_order_of(Book::status, Vec::<&str>::new())
                .order_by(Book::id),
            db
        )
        .await
    )
}

/// O05 `in_order_of` on the key, with a value no row has.
async fn o05(db: &Db) -> Value {
    let wanted: Vec<Id<Book>> = [8, 99, 3, 6].into_iter().map(Id::from).collect();
    json!(ids(Book::query().in_order_of(Book::id, wanted), db).await)
}

/// O06 NULLs first, ascending: the placement is written into the ORDER BY.
async fn o06(db: &Db) -> Value {
    json!(
        ids(
            Book::query().order_by((Book::rating.asc().nulls_first(), Book::id)),
            db
        )
        .await
    )
}

/// O07 NULLs last, ascending, and both placements descending.
async fn o07(db: &Db) -> Value {
    json!({
        "asc_last": ids(Book::query().order_by((Book::rating.asc().nulls_last(), Book::id)), db).await,
        "desc_first": ids(Book::query().order_by((Book::rating.desc().nulls_first(), Book::id)), db).await,
        "desc_last": ids(Book::query().order_by((Book::rating.desc().nulls_last(), Book::id)), db).await,
    })
}

/// O08 no placement: the adapter's own default (SQLite: NULL is smallest; PostgreSQL: largest).
async fn o08(db: &Db) -> Value {
    json!({
        "asc": ids(Book::query().order_by((Book::rating, Book::id)), db).await,
        "desc": ids(Book::query().order_by((Book::rating.desc(), Book::id)), db).await,
    })
}

/// O09 an association's column, through a join.
async fn o09(db: &Db) -> Value {
    json!({
        "asc": ids(Book::query().join(Book::author).order_by((Author::name, Book::id)), db).await,
        "desc": ids(Book::query().join(Book::author).order_by((Author::name.desc(), Book::id.desc())), db).await,
    })
}

/// O10 a joined column with a filter on the other side, then `reorder` replaces the order.
async fn o10(db: &Db) -> Value {
    let q = || {
        Book::query()
            .join(Book::author)
            .filter(Author::id.ne(Id::from(2)))
            .order_by((Author::name.desc(), Book::id))
    };
    json!({
        "joined": ids(q(), db).await,
        "reordered": ids(q().reorder(Book::title), db).await,
    })
}

/// O11 `reverse_order` of plain, mixed and NULL-placed orders.
async fn o11(db: &Db) -> Value {
    json!({
        "plain": ids(Book::query().order_by(Book::title).reverse_order(), db).await,
        "mixed": ids(Book::query().order_by((Book::status.asc(), Book::id.desc())).reverse_order(), db).await,
        "nulls": ids(Book::query().order_by((Book::rating.asc().nulls_first(), Book::id)).reverse_order(), db).await,
    })
}

/// O12 `reverse_order` of a function order (`LOWER(title)`).
async fn o12(db: &Db) -> Value {
    json!({
        "lower": ids(Book::query().order_by(lower(Book::title)).reverse_order(), db).await,
        "lower_desc": ids(Book::query().order_by(lower(Book::title).desc()).reverse_order(), db).await,
    })
}

/// O13 `reverse_order` with no order: the implicit order column, then the key, descending.
async fn o13(db: &Db) -> Value {
    let titles: Vec<String> = Book::query()
        .select(Book::title)
        .reverse_order()
        .all(db)
        .await
        .unwrap();
    json!({
        "model": ids(Book::query().reverse_order(), db).await,
        "select": titles,
    })
}

/// O14 `reverse_order` with nothing to fall back on is `IrreversibleOrderError`.
async fn o14(db: &Db) -> Value {
    let err = Loose::query().reverse_order().all(db).await.err();
    json!(err.map(|e| (e.label(), e.to_string())))
}

/// O15 `first` / `last` / `take` with no order use the implicit order column, then the key.
async fn o15(db: &Db) -> Value {
    json!({
        "first": Book::query().first(db).await.unwrap().map(|b| b.id.into_inner()),
        "last": Book::query().last(db).await.unwrap().map(|b| b.id.into_inner()),
        "first3": nums(Book::query().first_n(3, db).await.unwrap().into_iter().map(|b| b.id).collect()),
        "last3": nums(Book::query().last_n(3, db).await.unwrap().into_iter().map(|b| b.id).collect()),
        "explicit_first": Book::query().order_by(Book::title).first(db).await.unwrap().map(|b| b.id.into_inner()),
        "explicit_last": Book::query().order_by(Book::title).last(db).await.unwrap().map(|b| b.id.into_inner()),
    })
}

/// O16 order by `lower(title)` against the plain (case-sensitive) order.
async fn o16(db: &Db) -> Value {
    json!({
        "lower": ids(Book::query().order_by((lower(Book::title), Book::id)), db).await,
        "plain": ids(Book::query().order_by((Book::title, Book::id)), db).await,
    })
}

/// O17 `distinct` with an order.
async fn o17(db: &Db) -> Value {
    let formats: Vec<Option<String>> = Book::query()
        .distinct()
        .select(Book::format)
        .order_by(Book::format)
        .all(db)
        .await
        .unwrap();
    let statuses: Vec<String> = Book::query()
        .distinct()
        .select(Book::status)
        .order_by(Book::status.desc())
        .all(db)
        .await
        .unwrap();
    json!({"formats": formats, "statuses": statuses})
}

/// O18 orders add up; `reorder` replaces them; `reverse_order` after `reorder`.
async fn o18(db: &Db) -> Value {
    json!({
        "added": ids(Book::query().order_by(Book::status).order_by(Book::id.desc()), db).await,
        "reordered": ids(Book::query().order_by(Book::status).reorder(Book::position), db).await,
        "reordered_reversed": ids(Book::query().order_by(Book::status).reorder(Book::position).reverse_order(), db).await,
    })
}
