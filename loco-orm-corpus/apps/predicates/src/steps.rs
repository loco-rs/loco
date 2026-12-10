//! Predicates steps P01..P18 (D1905): ranges, NOT with NULLs, or/and/not grouping, lists with nil, LIKE
//! escaping. Each step returns the ids that match, in id order.

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use serde_json::{json, Value};

use loco_orm::LikePattern;

use crate::schema::Item;

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! {
    "P01" => p01, "P02" => p02, "P03" => p03, "P04" => p04, "P05" => p05, "P06" => p06,
    "P07" => p07, "P08" => p08, "P09" => p09, "P10" => p10, "P11" => p11, "P12" => p12,
    "P13" => p13, "P14" => p14, "P15" => p15, "P16" => p16, "P17" => p17, "P18" => p18,
}

async fn ids(q: Query<Item>, db: &Db) -> Vec<i64> {
    q.order_by(Item::id)
        .ids(db)
        .await
        .unwrap()
        .into_iter()
        .map(Id::into_inner)
        .collect()
}

fn f(c: Cond<Item>) -> Query<Item> {
    Item::filter(c)
}

/// P01 endless, beginless and exclusive-end ranges.
async fn p01(db: &Db) -> Value {
    json!({
        "endless": ids(f(Item::a.in_range(3..)), db).await,
        "beginless": ids(f(Item::a.in_range(..=3)), db).await,
        "beginless_excl": ids(f(Item::a.in_range(..3)), db).await,
    })
}

/// P02 closed and half-open ranges.
async fn p02(db: &Db) -> Value {
    json!({
        "closed": ids(f(Item::a.in_range(2..=5)), db).await,
        "exclusive": ids(f(Item::a.in_range(2..5)), db).await,
    })
}

/// P03 a range with neither end, and string ranges.
async fn p03(db: &Db) -> Value {
    json!({
        "unbounded": ids(f(Item::a.in_range::<_, i32>(..)), db).await,
        "strings": ids(f(Item::name.in_range("a".to_owned().."c".to_owned())), db).await,
    })
}

/// P04 `where.not` of a range: NULL rows are not in the range and not out of it.
async fn p04(db: &Db) -> Value {
    json!({
        "not_closed": ids(f(!Item::a.in_range(2..=5)), db).await,
        "not_endless": ids(f(!Item::a.in_range(3..)), db).await,
    })
}

/// P05 `where.not(a: [1, 2])`: NOT IN leaves out the NULL rows.
async fn p05(db: &Db) -> Value {
    json!(ids(f(Item::a.not_in_list([1, 2])), db).await)
}

/// P06 `where.not(a: [1, nil])`.
async fn p06(db: &Db) -> Value {
    json!({
        "not_one_or_nil": ids(f(!Item::a.in_list_nullable([Some(1), None])), db).await,
        "not_nil_only": ids(f(!Item::a.in_list_nullable([None::<i32>])), db).await,
        "not_nil": ids(f(!Item::a.is_null()), db).await,
    })
}

/// P07 `where.not(a: nil, b: 1)` is NOT (a IS NULL AND b = 1).
async fn p07(db: &Db) -> Value {
    json!(ids(f(!(Item::a.is_null() & Item::b.eq(1))), db).await)
}

/// P08 `where.not(a: 1, b: 2)` is NOT (a = 1 AND b = 2), and two `where.not`s are an AND of NOTs.
async fn p08(db: &Db) -> Value {
    json!({
        "nand": ids(f(!(Item::a.eq(2) & Item::b.eq(2))), db).await,
        "chained": ids(f(!Item::a.eq(2)).filter(!Item::b.eq(2)), db).await,
    })
}

/// P09 `or` between relations; a shared condition stays outside the OR.
async fn p09(db: &Db) -> Value {
    json!({
        "plain": ids(f(Item::a.eq(2)).or(f(Item::b.eq(1))), db).await,
        "common": ids(f(Item::a.eq(2) & Item::b.eq(2)).or(f(Item::a.eq(2) & Item::b.is_null())), db).await,
    })
}

/// P10 an `or` followed by `where`: the OR is grouped.
async fn p10(db: &Db) -> Value {
    json!(
        ids(
            f(Item::a.eq(2))
                .or(f(Item::a.eq(3)))
                .filter(Item::b.is_null()),
            db
        )
        .await
    )
}

/// P11 `where.not` after an `or`, and `or` of a negated relation.
async fn p11(db: &Db) -> Value {
    json!({
        "not_then_or": ids(f(!Item::a.eq(2)).or(f(Item::b.eq(3))), db).await,
        "or_then_not": ids(f(Item::a.eq(2)).or(f(Item::a.eq(3))).filter(!Item::b.eq(2)), db).await,
    })
}

/// P12 `and` of relations; a negated group.
async fn p12(db: &Db) -> Value {
    json!({
        "and": ids(f(Item::a.ge(2)).and(f(Item::b.le(1))), db).await,
        "not_group": ids(f(!(Item::a.eq(2) | Item::b.eq(1))), db).await,
    })
}

/// P13 lists with nil: `a: [1, nil]`, `[nil]`, `[]`, and a plain list.
async fn p13(db: &Db) -> Value {
    json!({
        "one_and_nil": ids(f(Item::a.in_list_nullable([Some(1), None])), db).await,
        "nil_only": ids(f(Item::a.in_list_nullable([None::<i32>])), db).await,
        "empty": ids(f(Item::a.in_list(Vec::<i32>::new())), db).await,
        "plain": ids(f(Item::a.in_list([1, 2, 3])), db).await,
        "two_and_nil": ids(f(Item::a.in_list_nullable([Some(2), Some(3), None])), db).await,
    })
}

/// P14 literal `%`, `_`, backslash and the escape character in `contains` / `starts_with` / `ends_with`.
async fn p14(db: &Db) -> Value {
    json!({
        "percent": ids(f(Item::name.contains("%")), db).await,
        "underscore": ids(f(Item::name.contains("_")), db).await,
        "backslash": ids(f(Item::name.contains("\\")), db).await,
        "bang": ids(f(Item::name.starts_with("!")), db).await,
        "lead_percent": ids(f(Item::name.starts_with("%")), db).await,
        "trail_underscore": ids(f(Item::name.ends_with("_")), db).await,
        "quote": ids(f(Item::name.contains("'")), db).await,
    })
}

/// P15 a pattern with its own wildcards, and one with an explicit escape.
async fn p15(db: &Db) -> Value {
    json!({
        "wild": ids(f(Item::name.like("a_b")), db).await,
        "percent_wild": ids(f(Item::name.like("%\\%%")), db).await,
        "escaped": ids(f(Item::name.like(LikePattern::new("100!%").escape('!'))), db).await,
        "escaped_underscore": ids(f(Item::name.like(LikePattern::new("a!_b").escape('!'))), db).await,
    })
}

/// P16 case: `ilike` is Arel `matches`; `like` is case-sensitive where the adapter can be.
async fn p16(db: &Db) -> Value {
    json!({
        "ilike_upper": ids(f(Item::name.ilike("PLAIN")), db).await,
        "ilike_prefix": ids(f(Item::name.ilike("P%")), db).await,
    })
}

/// P17 `NOT LIKE` leaves out NULL names.
async fn p17(db: &Db) -> Value {
    json!({
        "not_like": ids(f(Item::name.not_like("%\\%%")), db).await,
        "not_ilike": ids(f(Item::name.not_ilike("%A%")), db).await,
    })
}

/// P18 ranges, lists and negation together.
async fn p18(db: &Db) -> Value {
    json!({
        "range_and_nil_b": ids(f(Item::a.in_range(2..) & Item::b.is_null()), db).await,
        "list_or_range": ids(f(Item::a.in_list([1, 6]) | Item::b.in_range(..2)), db).await,
        "not_name_list": ids(f(!Item::name.in_list_nullable([Some("plain".to_owned()), None])), db).await,
    })
}
