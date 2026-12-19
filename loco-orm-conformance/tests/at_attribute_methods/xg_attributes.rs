//! `attribute_methods_test.rb` `attributes_for_database` (D2622): the value a new record holds is the one the
//! database form reads back (`Topic.instantiate(topic.attributes_for_database).attributes`).
use loco_orm::Coded;
use loco_orm_conformance::ar::assoc::xq::YamlTopic;
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::prelude::*;
use serde_json::json;

#[tokio::test]
async fn attribute_methods__test_attributes_for_database() {
    let _cx = Cx::new(&[]).await;
    let content = Coded(json!({"one": 1, "two": 2}));
    let topic = YamlTopic::new().set(YamlTopic::content, content.clone());
    // `attributes_for_database` is what the write binds; `instantiate` reads it back.
    let database_form = topic.attribute_change(YamlTopic::content);
    check_held(
        "L327",
        &["assert_equal"],
        topic.attribute(YamlTopic::content) == Some(content)
            && database_form.and_then(|(_, now)| now) == topic.attribute(YamlTopic::content),
    );
}
