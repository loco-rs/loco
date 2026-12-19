//! `associations/has_many_associations_test.rb`, rows that were `na` (SPRINT, XD): the counter
//! cache and the ids reader, read back from the database (a loaded row is a snapshot).
use loco_orm_conformance::ar::assoc::i2::*;
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["topics"];

async fn replies_of(topic: &Topic, tx: &impl Primary) -> (i64, i64) {
    let size = topic.related(Topic::replies).count().on(tx).await.unwrap();
    let counter = Topic::find(topic.id).on(tx).await.unwrap().replies_count;
    (i64::from(counter.unwrap_or(0)), size)
}

#[tokio::test]
async fn associations__has_many_associations__test_counter_cache_updates_in_memory_after_concat() {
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
    let (counter, size) = replies_of(&topic, &tx).await;
    check("L1365", &counter);
    check("L1366", &size);
    check("L1367", &size);
}

#[tokio::test]
async fn associations__has_many_associations__test_counter_cache_updates_in_memory_after_create() {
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
    let (counter, size) = replies_of(&topic, &tx).await;
    check("L1374", &counter);
    check("L1375", &size);
    check("L1376", &size);
}

#[tokio::test]
async fn associations__has_many_associations__test_counter_cache_updates_in_memory_after_create_with_array(
) {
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
    let (counter, size) = replies_of(&topic, &tx).await;
    check("L1386", &counter);
    check("L1387", &size);
    check("L1388", &size);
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
