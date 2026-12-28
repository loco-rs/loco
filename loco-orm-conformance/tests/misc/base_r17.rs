//! `base_test.rb` rows that were `na(R17)` (`record-is-a-value`) and have a typed form (D3023):
//! `first_or_initialize` answers a row or a new record, and says which (`persisted()`);
//! `previously_new_record?` is "the write changed the key" (`Saved::saved_change_to_attribute(id)`) and a
//! destroyed record's `previously_persisted?` is nearest to "its row is gone". A record that no write
//! returned has no such answer, and nothing answers `previously_persisted?` by name: a delete takes the record.
//! Those assertions are reported as left out.
use loco_orm_conformance::fixtures::topics;
use loco_orm_conformance::models::Topic;
use loco_orm_conformance::oracle::unchecked;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["topics"];

const NO_WRITE: &str =
    "only `Saved`, the result of a create or an update, knows what the write changed; a draft and a plain record do not";
const NOT_DELETED: &str =
    "a delete takes the record, so a draft or a record in hand was never deleted: no type has a `previously_persisted?`";

#[tokio::test]
async fn base__test_new_record_returns_boolean() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Topic.new.persisted?`: a draft is a type of its own (`Topic::new()`, `Unsaved<Topic>`) and never has a row, so
    // it has no such question; the one type that may hold a new record and says so without a write is this one.
    let new = Topic::filter(Topic::id.eq(Id::new(-1)))
        .first_or_initialize(Topic::new())
        .on(&tx)
        .await
        .unwrap();
    check("L942", &new.persisted());
    // `Topic.find(1).persisted?`: a plain `Topic` was read, and has no such question either; its state is told by
    // `Saved`, here of an update that sets nothing and so sends nothing.
    let found = Topic::find(Id::new(1)).on(&tx).await.unwrap();
    let found = found.change().update_saved().on(&tx).await.unwrap();
    check("L943", &found.persisted());
}

#[tokio::test]
async fn base__test_previously_new_record_returns_boolean() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    unchecked("L947", &["assert_equal"], NO_WRITE);
    let created = Topic::new().create_saved().on(&tx).await.unwrap();
    check("L948", &created.saved_change_to_attribute(Topic::id));
    // `Topic.find(..)`: the last write of a stored row did not create it.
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
    unchecked("L957", &["refute_predicate"], NO_WRITE);
}

#[tokio::test]
async fn base__test_previously_persisted_returns_boolean() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    for key in ["L961", "L962", "L963"] {
        unchecked(key, &["assert_equal"], NOT_DELETED);
    }
    // `Topic.first.destroy.previously_persisted?` and `.delete`: the record is gone with the call, so what is checked is
    // that its row, there before, is not there after.
    let first = Topic::query().first().on(&tx).await.unwrap().unwrap();
    let id = first.id;
    first.destroy().on(&tx).await.unwrap();
    check("L964", &Topic::find(id).on(&tx).await.is_err());
    let second = Topic::query().first().on(&tx).await.unwrap().unwrap();
    let id = second.id;
    second.delete().on(&tx).await.unwrap();
    check("L965", &Topic::find(id).on(&tx).await.is_err());
}
