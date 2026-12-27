//! `core_test.rb` inspect rows (D3213): Rails' `inspect` text of a record (`Model::inspect`).
use loco_orm::{Model as _, NewRow};
use loco_orm_conformance::ar::assoc::xq::decoded::Topic;
use loco_orm_conformance::oracle::{check_equals_recorded_expected_masked, check_match};
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["topics"];
/// The instants of the recording run (the fixture rows are stamped when they load).
const STAMPS: &[&str] = &["created_at", "updated_at"];

#[tokio::test]
async fn core__test_inspect_instance() {
    let _lock = crate::xq_inspect::INSPECT.lock().await;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = Topic::find(1).on(&tx).await.unwrap();
    check_equals_recorded_expected_masked("L22", &topic.inspect(), STAMPS);
}

#[tokio::test]
async fn core__test_inspect_with_attributes_for_inspect_all_lists_all_attributes() {
    let _lock = crate::xq_inspect::INSPECT.lock().await;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Topic.attributes_for_inspect = :all`, over a list that names one column.
    let _short = Topic::set_attributes_for_inspect(Topic::id);
    let _all = Topic::set_attributes_for_inspect_all();
    let topic = Topic::find(1).on(&tx).await.unwrap();
    check_equals_recorded_expected_masked("L74", &topic.inspect(), STAMPS);
}

#[tokio::test]
async fn core__test_full_inspect_lists_all_attributes() {
    let _lock = crate::xq_inspect::INSPECT.lock().await;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = Topic::find(1).on(&tx).await.unwrap();
    check_equals_recorded_expected_masked("L104", &topic.full_inspect(), STAMPS);
}

#[tokio::test]
async fn core__test_inspect_new_instance() {
    let _lock = crate::xq_inspect::INSPECT.lock().await;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = Topic::new()
        .set(Topic::author_email_address, "test@test.com")
        .unsaved(&tx)
        .await
        .unwrap();
    check_match("L47", &topic.inspect(), "Topic id: nil");
}
