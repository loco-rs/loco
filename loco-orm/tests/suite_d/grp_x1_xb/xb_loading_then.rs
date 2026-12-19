//! `Loading::then` (Rails `Promise#then`, D2110): a mapped handle, chains, and the error that skips the
//! block.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;

#[model(table_name = "xb_lt_notes")]
pub struct LtNote {
    pub id: Id<LtNote>,
    pub n: i32,
}

#[tokio::test]
async fn then_maps_chains_and_skips_on_error() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    loco_orm::raw::execute("create table xb_lt_notes (id integer primary key, n integer not null)")
        .run()
        .on(&db)
        .await
        .unwrap();
    for n in [1, 2, 3] {
        LtNote::new()
            .set(LtNote::n, n)
            .create()
            .on(&db)
            .await
            .unwrap();
    }
    let total = LtNote::query()
        .sum_async(LtNote::n)
        .on(&db)
        .await
        .unwrap()
        .then(|s| s.unwrap_or(0) * 10)
        .then(|s| s + 1);
    assert!(total.is_scheduled());
    assert_eq!(total.wait().await.unwrap(), 61);
    // A failed query is the read's error; the block does not run.
    loco_orm::raw::execute("drop table xb_lt_notes")
        .run()
        .on(&db)
        .await
        .unwrap();
    let ran = std::sync::atomic::AtomicBool::new(false);
    let failed = LtNote::query()
        .count_async()
        .on(&db)
        .await
        .unwrap()
        .then(|n| {
            ran.store(true, std::sync::atomic::Ordering::SeqCst);
            n
        });
    assert!(failed.wait().await.is_err());
    assert!(!ran.load(std::sync::atomic::Ordering::SeqCst));
}
