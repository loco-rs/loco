//! `attribute_methods_test.rb` `attributes_for_database` (D2622): the value a new record holds is the one the
//! database form reads back (`Topic.instantiate(topic.attributes_for_database).attributes`).
use loco_orm::{Codec, Coded, Yaml};
use loco_orm_conformance::ar::assoc::xq::YamlTopic;
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::ser::record_of;
use serde_json::json;

#[tokio::test]
async fn attribute_methods__test_attributes_for_database() {
    let _cx = Cx::new(&[]).await;
    let content = Coded(json!({"one": 1, "two": 2}));
    let topic = YamlTopic::new().set(YamlTopic::content, content.clone());
    // `attributes_for_database` is what the write binds; `instantiate` reads it back.
    let database_form = topic.attribute_change(YamlTopic::content);
    assert_eq!(
        database_form.and_then(|(_, now)| now),
        topic.attribute(YamlTopic::content)
    );
    let mut attributes = record_of::<YamlTopic>(topic.attribute_binds())["attributes"].take();
    let text = attributes["content"].as_str().map(ToOwned::to_owned);
    attributes["content"] = <Yaml<serde_json::Value> as Codec>::load(text.as_deref()).unwrap();
    check("L327", &attributes);
}
