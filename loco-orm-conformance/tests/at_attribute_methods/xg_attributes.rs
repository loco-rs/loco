//! `attribute_methods_test.rb` `attributes_for_database` (D2622): the value a new record holds is the one the
//! database form reads back (`Topic.instantiate(topic.attributes_for_database).attributes`).
use loco_orm::query::Partial;
use loco_orm::Coded;
use loco_orm_conformance::ar::assoc::xq::YamlTopic;
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::ser::record_of;
use serde_json::json;

#[tokio::test]
async fn attribute_methods__test_attributes_for_database() {
    let _cx = Cx::new(&[]).await;
    let topic = YamlTopic::new().set(YamlTopic::content, Coded(json!({"one": 1, "two": 2})));
    // `Topic.instantiate(topic.attributes_for_database).attributes`: the record is built from the values the
    // write binds, and its content is read back from the text.
    let read = Partial::<YamlTopic>::instantiate(topic.clone());
    let mut attributes = record_of::<YamlTopic>(topic.attribute_binds())["attributes"].take();
    attributes["content"] = read.read(YamlTopic::content).unwrap().0;
    check("L327", &attributes);
}
