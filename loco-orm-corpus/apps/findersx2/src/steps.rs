//! Findersx2 steps F01..F14 (D2006): `find_by!`, `find` with a list and its errors, `find_or_initialize_by` /
//! `find_or_create_by` with a block, `create_or_find_by` on a unique index, `first!` / `last!` / `take!`,
//! `second` .. `fifth`, `forty_two`, and the text of each error.

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::Item;

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! {
    "F01" => f01, "F02" => f02, "F03" => f03, "F04" => f04, "F05" => f05, "F06" => f06,
    "F07" => f07, "F08" => f08, "F09" => f09, "F10" => f10, "F11" => f11, "F12" => f12,
    "F13" => f13, "F14" => f14,
}

fn id(n: i64) -> Id<Item> {
    Id::from(n)
}

fn msg(e: &Error) -> String {
    e.to_string()
}

fn ids(rows: &[Item]) -> Vec<i64> {
    rows.iter().map(|r| r.id.into_inner()).collect()
}

/// F01 `find_by!`: a hit, and the miss with its message.
async fn f01(db: &Db) -> Value {
    let hit = Item::filter(Item::name.eq("bee"))
        .take_or_fail(db)
        .await
        .unwrap();
    let miss = Item::filter(Item::name.eq("zzz"))
        .take_or_fail(db)
        .await
        .err();
    json!({"hit": hit.id.into_inner(), "miss": miss.as_ref().map(|e| (e.label(), msg(e)))})
}

/// F02 `find_by` with several conditions: a hit, a miss is nil.
async fn f02(db: &Db) -> Value {
    let hit = Item::find_by(Item::grp.eq(2) & Item::qty.gt(30), db)
        .await
        .unwrap();
    let miss = Item::find_by(Item::grp.eq(2) & Item::qty.gt(99), db)
        .await
        .unwrap();
    json!({"hit": hit.map(|i| i.id.into_inner()), "miss": miss.map(|i| i.id.into_inner())})
}

/// F03 `find([ids])` returns the rows in the order asked, duplicates and all.
async fn f03(db: &Db) -> Value {
    let rows = Item::find_many([id(3), id(1), id(2)], db).await.unwrap();
    let dup = Item::find_many([id(1), id(1)], db).await;
    let one = Item::find_many([id(2)], db).await.unwrap();
    json!({"ordered": ids(&rows), "dup": dup.map(|r| ids(&r)).map_err(|e| msg(&e)).unwrap_or_default(), "one": ids(&one)})
}

/// F04 a missing id: the message names the key and the id.
async fn f04(db: &Db) -> Value {
    let e = Item::find(id(99), db).await.err();
    json!({"label": e.as_ref().map(Error::label), "message": e.as_ref().map(msg)})
}

/// F05 a list with a missing id: the message says how many were found.
async fn f05(db: &Db) -> Value {
    let e = Item::find_many([id(1), id(99)], db).await.err();
    let e2 = Item::find_many([id(98), id(99), id(1)], db).await.err();
    json!({"one_missing": e.as_ref().map(msg), "two_missing": e2.as_ref().map(msg)})
}

/// F06 an empty list finds nothing.
async fn f06(db: &Db) -> Value {
    let rows = Item::find_many(Vec::<Id<Item>>::new(), db).await.unwrap();
    json!(ids(&rows))
}

/// F07 `find_or_initialize_by` with a block: a new record takes the block's values; an existing one is as stored.
async fn f07(db: &Db) -> Value {
    let found = Item::query()
        .find_or_initialize_by(
            Item::name.eq("ant"),
            Item::new().set(Item::grp, 9).set(Item::qty, 9),
            db,
        )
        .await
        .unwrap();
    let built = Item::query()
        .find_or_initialize_by(
            Item::name.eq("gnu"),
            Item::new()
                .set(Item::name, "gnu")
                .set(Item::grp, 7)
                .set(Item::qty, 77),
            db,
        )
        .await
        .unwrap();
    let describe = |o: &loco_orm::OrNew<Item>| match o {
        loco_orm::OrNew::Found(i) => json!(["found", i.id.into_inner(), i.name, i.grp, i.qty]),
        loco_orm::OrNew::New(d) => {
            json!(["new", d.get(Item::name), d.get(Item::grp), d.get(Item::qty)])
        }
    };
    json!({"found": describe(&found), "built": describe(&built), "rows": Item::query().count(db).await.unwrap()})
}

/// F08 `find_or_create_by` with a block.
async fn f08(db: &Db) -> Value {
    let (made, created) = Item::query()
        .find_or_create_by(
            Item::name.eq("hen"),
            Item::new()
                .set(Item::name, "hen")
                .set(Item::grp, 4)
                .set(Item::qty, 70),
            db,
        )
        .await
        .unwrap();
    let (again, created_again) = Item::query()
        .find_or_create_by(
            Item::name.eq("hen"),
            Item::new()
                .set(Item::name, "hen")
                .set(Item::grp, 5)
                .set(Item::qty, 71),
            db,
        )
        .await
        .unwrap();
    json!({"first": [made.id.into_inner(), made.grp, created], "again": [again.id.into_inner(), again.grp, created_again]})
}

/// F09 `create_or_find_by` on the unique `name`: an existing row is returned, not created.
async fn f09(db: &Db) -> Value {
    let (made, created) = Item::query()
        .create_or_find_by(
            Item::name.eq("ibis"),
            Item::new()
                .set(Item::name, "ibis")
                .set(Item::grp, 4)
                .set(Item::qty, 80),
            db,
        )
        .await
        .unwrap();
    let (existing, created2) = Item::query()
        .create_or_find_by(
            Item::name.eq("ibis"),
            Item::new()
                .set(Item::name, "ibis")
                .set(Item::grp, 6)
                .set(Item::qty, 81),
            db,
        )
        .await
        .unwrap();
    json!({"made": [made.id.into_inner(), made.qty, created], "existing": [existing.id.into_inner(), existing.qty, created2], "count": Item::query().count(db).await.unwrap()})
}

/// F10 `first!` / `last!` / `take!`: rows, and the miss message.
async fn f10(db: &Db) -> Value {
    let first = Item::query().first_or_fail(db).await.unwrap();
    let last = Item::query().last_or_fail(db).await.unwrap();
    let take = Item::filter(Item::grp.eq(3))
        .take_or_fail(db)
        .await
        .unwrap();
    let none = Item::filter(Item::grp.eq(99));
    let e1 = none.clone().first_or_fail(db).await.err();
    let e2 = none.clone().last_or_fail(db).await.err();
    let e3 = none.take_or_fail(db).await.err();
    json!({
        "first": first.id.into_inner(), "last": last.id.into_inner(), "take_in_group": take.grp,
        "first_miss": e1.as_ref().map(msg), "last_miss": e2.as_ref().map(msg), "take_miss": e3.as_ref().map(msg),
    })
}

/// F11 `second` .. `fifth` and `forty_two`.
async fn f11(db: &Db) -> Value {
    let nth = |n: u64| async move {
        Item::query()
            .nth(n, db)
            .await
            .unwrap()
            .map(|i| i.id.into_inner())
    };
    json!({
        "second": nth(1).await, "third": nth(2).await, "fourth": nth(3).await, "fifth": nth(4).await,
        "forty_two": nth(41).await,
        "second_to_last": Item::query().nth_last(1, db).await.unwrap().map(|i| i.id.into_inner()),
        "third_to_last": Item::query().nth_last(2, db).await.unwrap().map(|i| i.id.into_inner()),
    })
}

/// F12 the same on a narrowed and ordered relation.
async fn f12(db: &Db) -> Value {
    let q = || Item::filter(Item::grp.ge(2)).order(Item::qty.desc());
    json!({
        "first": q().first(db).await.unwrap().map(|i| i.id.into_inner()),
        "second": q().nth(1, db).await.unwrap().map(|i| i.id.into_inner()),
        "last": q().last(db).await.unwrap().map(|i| i.id.into_inner()),
        "fifth_miss": q().nth(4, db).await.unwrap().map(|i| i.id.into_inner()),
    })
}

/// F13 `first(n)` / `last(n)` (a limit) and `find_by` with an order.
async fn f13(db: &Db) -> Value {
    let first3 = Item::query().first_n(3, db).await.unwrap();
    let last2 = Item::query().last_n(2, db).await.unwrap();
    json!({"first3": ids(&first3), "last2": ids(&last2)})
}

/// F14 `find` on a relation that does not hold the row, with its message.
async fn f14(db: &Db) -> Value {
    let e = Item::filter(Item::grp.eq(1)).find(id(5), db).await.err();
    let ok = Item::filter(Item::grp.eq(1)).find(id(2), db).await.unwrap();
    json!({"miss": e.as_ref().map(msg), "hit": ok.id.into_inner()})
}
