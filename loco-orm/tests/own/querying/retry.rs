//! Which reads may be sent again after a lost connection (`allow_retry`): one raw part anywhere is enough to refuse.
use std::sync::{Arc, Mutex};

use loco_orm::sql::{abs, case, exists, lower, sum, Window};

use super::*;

/// `allow_retry` of each statement sent, in order.
fn flags(db: &Db) -> Arc<Mutex<Vec<bool>>> {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    db.on_statement(move |event| log.lock().unwrap().push(event.allow_retry()));
    seen
}

#[tokio::test]
async fn one_raw_part_makes_a_read_unsafe_to_send_again() {
    for db in shops("own_qy_retry").await {
        let seen = flags(&db);
        let last = || seen.lock().unwrap().last().copied().unwrap();
        let north = ["North"];
        // Every read below picks North; what differs is where the function sits.
        for (what, cond, want) in [
            ("plain between", Shop::rank.between(1, 9), true),
            ("function between", abs(Shop::rank).between(1, 1), false),
        ] {
            let got = Shop::filter(cond).select(Shop::name).all().on(&db).await;
            assert_eq!(got.unwrap(), north, "{what}");
            assert_eq!(last(), want, "{what}");
        }
        let positive = || Shop::rank.gt(0);
        for (what, value, want) in [
            (
                "plain case",
                case().when(positive(), Shop::rank).otherwise(0),
                true,
            ),
            (
                "condition",
                case().when(abs(Shop::rank).eq(1), Shop::rank).otherwise(0),
                false,
            ),
            (
                "value",
                case().when(positive(), abs(Shop::rank)).otherwise(0),
                false,
            ),
        ] {
            let got = Shop::filter(value.eq(1))
                .select(Shop::name)
                .all()
                .on(&db)
                .await;
            assert_eq!(got.unwrap(), north, "{what}");
            assert_eq!(last(), want, "{what}");
        }
    }
}

#[tokio::test]
async fn a_raw_join_condition_makes_a_read_unsafe_to_send_again() {
    for db in shops("own_qy_retry_join").await {
        let seen = flags(&db);
        for (cond, want) in [
            (Item::shop_id.eq(Shop::id), true),
            (abs(Item::shop_id).eq(abs(Shop::id)), false),
        ] {
            let rows = Shop::query().join_on::<Item, _, _>(cond).count();
            assert_eq!(rows.on(&db).await.unwrap(), 3);
            assert_eq!(seen.lock().unwrap().last(), Some(&want));
        }
    }
}

/// The same for the text operators, a subquery, a window and a filtered total.
#[tokio::test]
async fn a_raw_part_is_found_wherever_it_stands() {
    for db in shops("own_qy_retry_deep").await {
        let seen = flags(&db);
        let last = || seen.lock().unwrap().last().copied().unwrap();
        let mut conds = vec![
            ("starts", Shop::filter(Shop::name.starts_with("Nor")), true),
            (
                "starts, function",
                Shop::filter(lower(Shop::name).starts_with("nor")),
                false,
            ),
            ("ends", Shop::filter(Shop::name.ends_with("rth")), true),
            (
                "ends, function",
                Shop::filter(lower(Shop::name).ends_with("north")),
                false,
            ),
            ("contains", Shop::filter(Shop::name.contains("Nor")), true),
            (
                "contains, function",
                Shop::filter(lower(Shop::name).contains("nor")),
                false,
            ),
            ("like", Shop::filter(Shop::name.like("N%")), true),
            (
                "like, function",
                Shop::filter(lower(Shop::name).like("n%")),
                false,
            ),
            (
                "distinct",
                Shop::filter(Shop::rank.is_distinct_from(-2)),
                true,
            ),
            (
                "distinct, function",
                Shop::filter(abs(Shop::rank).is_distinct_from(2)),
                false,
            ),
            ("list", Shop::filter(Shop::rank.in_list([1, 5])), true),
            (
                "list, function",
                Shop::filter(abs(Shop::rank).in_list([1, 5])),
                false,
            ),
            (
                "exists",
                Shop::filter(exists(
                    Item::filter(Item::name.eq("Tea"))
                        .correlate::<Shop>()
                        .filter(Item::shop_id.eq(Shop::id)),
                )),
                true,
            ),
            (
                "exists, function",
                Shop::filter(exists(
                    Item::filter(lower(Item::name).eq("tea"))
                        .correlate::<Shop>()
                        .filter(Item::shop_id.eq(Shop::id)),
                )),
                false,
            ),
        ];
        if db.dialect() == Dialect::Postgres {
            conds.push(("regexp", Shop::filter(Shop::name.regexp("^N")), true));
            conds.push((
                "regexp, function",
                Shop::filter(lower(Shop::name).regexp("^n")),
                false,
            ));
        }
        for (what, query, want) in conds {
            let got = query.select(Shop::name).all().on(&db).await;
            assert_eq!(got.unwrap(), ["North"], "{what}");
            assert_eq!(last(), want, "{what}");
        }
        for (what, total, want) in [
            ("total", sum(Shop::rank).filter(Shop::rank.gt(0)), true),
            (
                "total of a function",
                sum(abs(Shop::rank)).filter(Shop::rank.gt(0)),
                false,
            ),
            (
                "total where a function",
                sum(Shop::rank).filter(abs(Shop::rank).eq(1)),
                false,
            ),
        ] {
            let got = Shop::query().select(total).one().on(&db).await;
            assert_eq!(got.unwrap(), Some(1), "{what}");
            assert_eq!(last(), want, "{what}");
        }
        for (what, total, want) in [
            ("window", sum(Shop::rank).over(Window::new()), true),
            (
                "window of a function",
                sum(abs(Shop::rank) - 2).over(Window::new()),
                false,
            ),
        ] {
            let got = Shop::query().select(total).all().on(&db).await;
            assert_eq!(got.unwrap(), [Some(-1), Some(-1)], "{what}");
            assert_eq!(last(), want, "{what}");
        }
    }
}
