//! `yaml_serialization_test.rb` (D2624): a record dumped to YAML and loaded back. A model is a value: the app derives
//! `Serialize` / `Deserialize` on it and the YAML is serde's. Rails' own `!ruby/object` wire format is Ruby-only.
use loco_orm::Coded;
use loco_orm_conformance::ar::assoc::xg::round_trip::Topic as RoundTripTopic;
use loco_orm_conformance::ar::assoc::xg::RoundTripContentTopic;
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["topics", "authors", "author_addresses", "posts"];

/// The record as Rails shows it: the columns as stored, `content` decoded (`serialize :content`).
fn shown(topic: &RoundTripTopic) -> serde_json::Value {
    let mut value = loco_orm_conformance::ser::record(topic);
    value["attributes"]["content"] = serde_json::json!(topic.content.0);
    value
}

fn dump<T: serde::Serialize>(value: &T) -> String {
    serde_yaml::to_string(value).expect("dump")
}

fn load<T: serde::de::DeserializeOwned>(payload: &str) -> T {
    serde_yaml::from_str(payload).expect("load")
}

#[tokio::test]
async fn yaml_serialization__test_to_yaml_with_time_with_zone_should_not_raise_exception() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut topic = RoundTripTopic::find(1).on(&tx).await.unwrap();
    topic.written_on = Some(
        chrono::NaiveDate::from_ymd_opt(2026, 12, 11)
            .unwrap()
            .and_hms_opt(1, 2, 3)
            .unwrap(),
    );
    check_held(
        "L15",
        &["assert_nothing_raised"],
        serde_yaml::to_string(&topic).is_ok(),
    );
}

#[tokio::test]
async fn yaml_serialization__test_roundtrip() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = RoundTripTopic::find(1).on(&tx).await.unwrap();
    check("L23", &shown(&topic));
    let t: RoundTripTopic = load(&dump(&topic));
    check("L25", &shown(&t));
}

#[tokio::test]
async fn yaml_serialization__test_psych_roundtrip() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = RoundTripTopic::find(1).on(&tx).await.unwrap();
    check("L35", &shown(&topic));
    let t: RoundTripTopic = load(&dump(&topic));
    check("L37", &shown(&t));
}

#[tokio::test]
async fn yaml_serialization__test_roundtrip_serialized_column() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = RoundTripContentTopic::new()
        .set(
            RoundTripContentTopic::content,
            Coded(serde_json::json!({"omg": "lol"})),
        )
        .create()
        .on(&tx)
        .await
        .unwrap();
    let t: RoundTripContentTopic = load(&dump(&topic));
    check("L30", &t.content.0);
}

#[tokio::test]
async fn yaml_serialization__test_active_record_relation_serialization() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let all = RoundTripTopic::query().all().on(&tx).await.unwrap();
    check_held(
        "L48",
        &["assert_nothing_raised"],
        serde_yaml::to_string(&vec![all]).is_ok(),
    );
}

#[tokio::test]
async fn yaml_serialization__test_cast_types_are_not_changed_on_round_trip() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Topic.new(parent_id: "123")`: the column is an integer, the value is cast.
    let topic = RoundTripTopic::new()
        .set(RoundTripTopic::content, Coded(String::new()))
        .set(RoundTripTopic::parent_id, 123)
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L61", &topic.parent_id);
    let t: RoundTripTopic = load(&dump(&topic));
    check("L62", &t.parent_id);
}

#[tokio::test]
async fn yaml_serialization__test_yaml_encoding_keeps_false_values() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut topic = RoundTripTopic::find(1).on(&tx).await.unwrap();
    topic.approved = Some(false);
    let dumped: RoundTripTopic = load(&dump(&topic));
    check("L149", &dumped.approved);
}
