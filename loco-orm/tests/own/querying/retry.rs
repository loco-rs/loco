//! Which reads may be sent again after a lost connection (`allow_retry`): one raw part anywhere is enough to refuse.
use std::sync::{Arc, Mutex};

use loco_orm::sql::{abs, case};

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
