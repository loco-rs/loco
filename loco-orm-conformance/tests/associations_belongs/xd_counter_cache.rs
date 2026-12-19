//! `counter_cache_test.rb`, rows that were `na(R17)` (SPRINT, XD): the counter is read back from the
//! database, and `reset_counters` takes the typed relation (a string spelling does not exist).
use loco_orm_conformance::ar::assoc::i2::*;
use loco_orm_conformance::ar::assoc::xd::XdSpecialTopic;
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["topics"];

async fn replies_count(id: Id<Topic>, tx: &Transaction<'_>) -> i64 {
    i64::from(
        Topic::find(id)
            .on(tx)
            .await
            .unwrap()
            .replies_count
            .unwrap_or(0),
    )
}

#[tokio::test]
async fn counter_cache__test_reset_counters_with_string_argument() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let id = Id::<Topic>::new(1);
    // `Topic.increment_counter("replies_count", id)`: the counter column is named by its column.
    Topic::counters([id])
        .add(Topic::replies_count, 1)
        .update()
        .on(&tx)
        .await
        .unwrap();
    let before = replies_count(id, &tx).await;
    // `Topic.reset_counters(id, "replies")`: the relation is the typed name.
    Topic::counters([id])
        .reset(Topic::replies)
        .update()
        .on(&tx)
        .await
        .unwrap();
    check_held(
        "L125",
        &["assert_difference"],
        replies_count(id, &tx).await - before == -1,
    );
}

#[tokio::test]
async fn counter_cache__test_reset_counters_with_string_id() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let id = Id::<Topic>::new(1);
    check_held("L131", &["assert"], replies_count(id, &tx).await > 0);
    Topic::counters([id])
        .add(Topic::replies_count, 1)
        .update()
        .on(&tx)
        .await
        .unwrap();
    let before = replies_count(id, &tx).await;
    // `Topic.reset_counters(@topic.id.to_s, :replies)`: the id is typed; the text is its Rails spelling.
    Topic::counters([Id::<Topic>::new("1".parse().unwrap())])
        .reset(Topic::replies)
        .update()
        .on(&tx)
        .await
        .unwrap();
    check_held(
        "L134",
        &["assert_difference"],
        replies_count(id, &tx).await - before == -1,
    );
}

#[tokio::test]
async fn counter_cache__test_reset_counter_works_with_select_declared_on_association() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let special = XdSpecialTopic::new()
        .set(XdSpecialTopic::title, "Special")
        .set(XdSpecialTopic::type_, "SpecialTopic")
        .create()
        .on(&tx)
        .await
        .unwrap();
    XdSpecialTopic::counters([special.id])
        .add(XdSpecialTopic::replies_count, 1)
        .update()
        .on(&tx)
        .await
        .unwrap();
    let before = XdSpecialTopic::find(special.id)
        .on(&tx)
        .await
        .unwrap()
        .replies_count
        .unwrap_or(0);
    XdSpecialTopic::counters([special.id])
        .reset(XdSpecialTopic::lightweight_special_replies)
        .update()
        .on(&tx)
        .await
        .unwrap();
    let after = XdSpecialTopic::find(special.id)
        .on(&tx)
        .await
        .unwrap()
        .replies_count
        .unwrap_or(0);
    check_held(
        "L289",
        &["assert_difference"],
        i64::from(after) - i64::from(before) == -1,
    );
}
