//! `attribute_methods_test.rb` `attribute_for_inspect` rows (D3603): `Model::attribute_inspect`
//! of a string (cut at 50 characters, through `alias_attribute` too), a time, a YAML-serialised
//! list (the decoded value, `Coded<Yaml<_>>`) and a non-key `id` column.
use loco_orm::{Coded, Model as _};
use loco_orm_conformance::ar::assoc::t3::Topic as StiTopic;
use loco_orm_conformance::ar::assoc::xq::{TitlePrimaryKeyTopic, YamlTopic};
use loco_orm_conformance::oracle::check_match;
use loco_orm_conformance::prelude::*;
use serde_json::json;

const FIXTURES: &[&str] = &["topics"];
const LONG_TITLE: &str =
    "The First Topic Now Has A Title With\nNewlines And More Than 50 Characters";

#[tokio::test]
async fn attribute_methods__test_attribute_for_inspect_with_a_string() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut t = YamlTopic::find(1).on(&tx).await.unwrap();
    t.title = Some(LONG_TITLE.to_owned());
    check("L129", &t.attribute_inspect(YamlTopic::title));
    check("L130", &t.attribute_inspect(YamlTopic::heading));
}

#[tokio::test]
async fn attribute_methods__test_attribute_for_inspect_with_a_date() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let t = YamlTopic::find(1).on(&tx).await.unwrap();
    check("L136", &t.attribute_inspect(YamlTopic::written_on));
}

#[tokio::test]
async fn attribute_methods__test_attribute_for_inspect_with_an_array() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut t = YamlTopic::find(1).on(&tx).await.unwrap();
    t.content = Coded(json!(["some_value"]));
    check_match(
        "L142",
        &t.attribute_inspect(YamlTopic::content),
        r#"\["some_value"\]"#,
    );
}

#[tokio::test]
async fn attribute_methods__test_attribute_for_inspect_with_a_long_array() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut t = YamlTopic::find(1).on(&tx).await.unwrap();
    t.content = Coded(json!((1..=11).collect::<Vec<i32>>()));
    check("L149", &t.attribute_inspect(YamlTopic::content));
}

#[tokio::test]
async fn attribute_methods__test_attribute_for_inspect_with_a_non_primary_key_id_attribute() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let first = StiTopic::find(Id::new(1)).on(&tx).await.unwrap();
    let mut t: TitlePrimaryKeyTopic = first.becomes().unwrap();
    t.title = LONG_TITLE.to_owned();
    check("L156", &t.attribute_inspect(TitlePrimaryKeyTopic::topic_id));
}
