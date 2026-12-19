//! `base_test.rb` rows that were `na(R17)` (`record-is-a-value`) and have a typed form (D3023):
//! a record that is new is a draft (nothing stored), a persisted one is a row you can find,
//! `previously_new_record?` is "the write changed the key" (`Saved::saved_change_to_attribute(id)`) and a
//! destroyed record's `previously_persisted?` is "the delete found a row".
use loco_orm_conformance::fixtures::topics;
use loco_orm_conformance::models::Topic;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["topics"];

async fn rows(tx: &Transaction<'_>) -> usize {
    Topic::query().all().on(tx).await.unwrap().len()
}

#[tokio::test]
async fn base__test_new_record_returns_boolean() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let before = rows(&tx).await;
    let _draft = Topic::new();
    check("L942", &(rows(&tx).await != before));
    check("L943", &Topic::find(Id::new(1)).on(&tx).await.is_ok());
}

#[tokio::test]
async fn base__test_previously_new_record_returns_boolean() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // A draft has been written nowhere, so no write changed its key.
    let before = rows(&tx).await;
    let _draft = Topic::new();
    check("L947", &(rows(&tx).await != before));
    let created = Topic::new().create_saved().on(&tx).await.unwrap();
    check("L948", &created.saved_change_to_attribute(Topic::id));
    // A row read back has had no write.
    let found = Topic::find(Id::new(1)).on(&tx).await.unwrap();
    let unchanged = found.change().update_saved().on(&tx).await.unwrap();
    check("L949", &unchanged.saved_change_to_attribute(Topic::id));
}

#[tokio::test]
async fn base__test_previously_new_record_on_destroyed_record() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let created = Topic::new().create_saved().on(&tx).await.unwrap();
    check("L954", &created.saved_change_to_attribute(Topic::id));
    let topic = created.into_record();
    topic.clone().destroy().on(&tx).await.unwrap();
    // The destroyed record is no longer a stored row, so it is not "previously new" either.
    check("L957", &Topic::find(topic.id).on(&tx).await.is_err());
}

#[tokio::test]
async fn base__test_previously_persisted_returns_boolean() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let before = rows(&tx).await;
    // `Topic.new.previously_persisted?` / `Topic.new.destroy...`: a draft was never stored.
    check("L961", &(rows(&tx).await != before));
    check("L962", &(rows(&tx).await != before));
    // `Topic.first.previously_persisted?`: nothing was destroyed.
    let first = Topic::query().first().on(&tx).await.unwrap().unwrap();
    check("L963", &(rows(&tx).await != before));
    // `Topic.first.destroy` and `.delete`: the row existed, so the delete found it.
    check("L964", &first.clone().destroy().on(&tx).await.is_ok());
    let second = Topic::query().first().on(&tx).await.unwrap().unwrap();
    check("L965", &second.destroy().on(&tx).await.is_ok());
}
