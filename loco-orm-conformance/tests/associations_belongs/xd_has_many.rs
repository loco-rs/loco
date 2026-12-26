//! `associations/has_many_associations_test.rb`, rows that were `na` (SPRINT, XD): the counter
//! cache and the ids reader, read back from the database (a loaded row is a snapshot).
use loco_orm_conformance::ar::assoc::i2::*;
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["topics"];

/// The counter on the topic in hand, `replies.size` on it, and `reload.replies.size`.
async fn counted_in_memory(topic: &Topic, tx: &impl Primary, [counter, size, reloaded]: [&str; 3]) {
    check(counter, &topic.replies_count);
    check(
        size,
        &topic.assoc(Topic::replies).size().on(tx).await.unwrap(),
    );
    let topic = topic.reload().on(tx).await.unwrap();
    check(
        reloaded,
        &topic.assoc(Topic::replies).size().on(tx).await.unwrap(),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_counter_cache_updates_in_memory_after_concat() {
    // The counter of the owner in hand stays as it was, and `size` answers from it.
    if loco_orm_conformance::oracle::known_gap(
        loco_orm_conformance::oracle::Dialect::Sqlite,
        "in-memory-counter",
    ) {
        return;
    }
    if loco_orm_conformance::oracle::known_gap(
        loco_orm_conformance::oracle::Dialect::Postgres,
        "in-memory-counter",
    ) {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = Topic::new()
        .set(Topic::title, "Zoom-zoom-zoom")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let reply = Reply::new()
        .set(Reply::title, "re: zoom")
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `topic.replies << reply`
    topic
        .assoc(Topic::replies)
        .push(&reply)
        .on(&tx)
        .await
        .unwrap();
    counted_in_memory(&topic, &tx, ["L1365", "L1366", "L1367"]).await;
}

#[tokio::test]
async fn associations__has_many_associations__test_counter_cache_updates_in_memory_after_create() {
    // The counter of the owner in hand stays as it was, and `size` answers from it.
    if loco_orm_conformance::oracle::known_gap(
        loco_orm_conformance::oracle::Dialect::Sqlite,
        "in-memory-counter",
    ) {
        return;
    }
    if loco_orm_conformance::oracle::known_gap(
        loco_orm_conformance::oracle::Dialect::Postgres,
        "in-memory-counter",
    ) {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = Topic::new()
        .set(Topic::title, "Zoom-zoom-zoom")
        .create()
        .on(&tx)
        .await
        .unwrap();
    topic
        .assoc(Topic::replies)
        .create(Reply::new().set(Reply::title, "re: zoom"))
        .on(&tx)
        .await
        .unwrap();
    counted_in_memory(&topic, &tx, ["L1374", "L1375", "L1376"]).await;
}

#[tokio::test]
async fn associations__has_many_associations__test_counter_cache_updates_in_memory_after_create_with_array(
) {
    // The counter of the owner in hand stays as it was, and `size` answers from it.
    if loco_orm_conformance::oracle::known_gap(
        loco_orm_conformance::oracle::Dialect::Sqlite,
        "in-memory-counter",
    ) {
        return;
    }
    if loco_orm_conformance::oracle::known_gap(
        loco_orm_conformance::oracle::Dialect::Postgres,
        "in-memory-counter",
    ) {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = Topic::new()
        .set(Topic::title, "Zoom-zoom-zoom")
        .create()
        .on(&tx)
        .await
        .unwrap();
    topic
        .assoc(Topic::replies)
        .create_all([
            Reply::new().set(Reply::title, "re: zoom"),
            Reply::new().set(Reply::title, "re: zoom 2"),
        ])
        .on(&tx)
        .await
        .unwrap();
    counted_in_memory(&topic, &tx, ["L1386", "L1387", "L1388"]).await;
}

#[tokio::test]
async fn associations__has_many_associations__test_ids_reader_memoization() {
    use loco_orm_conformance::ar::assoc::f2::{Car, FunkyBulb};
    let cx = Cx::new(&["cars"]).await;
    let tx = cx.tx().await;
    let car = Car::new()
        .set(Car::name, "Tofaş")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let bulb = FunkyBulb::new()
        .set(FunkyBulb::car_id, car.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `car.bulb_ids`; `assert_no_queries { car.bulb_ids }` reads the memoized ids (no value of ours, D178).
    let ids: Vec<i64> = car
        .related(Car::funky_bulbs)
        .ids()
        .on(&tx)
        .await
        .unwrap()
        .into_iter()
        .map(|id| *id.get())
        .collect();
    check("L3157", &ids);
    let bulb2 = car
        .assoc(Car::funky_bulbs)
        .create(FunkyBulb::new())
        .on(&tx)
        .await
        .unwrap();
    let mut ids: Vec<i64> = car
        .related(Car::funky_bulbs)
        .ids()
        .on(&tx)
        .await
        .unwrap()
        .into_iter()
        .map(|id| *id.get())
        .collect();
    ids.sort_unstable();
    check("L3162", &ids);
    let _ = (bulb, bulb2);
}

#[tokio::test]
async fn associations__has_many_associations__test_create_followed_by_save_does_not_load_target() {
    use loco_orm_conformance::ar::assoc::w1::{WClient, WFirm};
    let cx = Cx::new(&["companies"]).await;
    let tx = cx.tx().await;
    let firm = WFirm::find(1).on(&tx).await.unwrap();
    firm.assoc(WFirm::clients_of_firm)
        .create(WClient::new().set(WClient::name, "Another Client"))
        .on(&tx)
        .await
        .unwrap();
    // `assert companies(:first_firm).save`: nothing to write, and the save reads no client:
    // the association's target stays unloaded (no `SELECT` of the clients was sent).
    let (saved, sql) = capture(firm.change().update().on(&tx)).await;
    check_held("L1274", &["assert"], saved.is_ok());
    let loaded = sql
        .statements
        .iter()
        .any(|s| s.trim_start().to_uppercase().starts_with("SELECT"));
    check_held("L1275", &["refute_predicate"], !loaded);
}
