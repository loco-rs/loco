//! `yaml_serialization_test.rb` (D2624): a record dumped to YAML and loaded back. A model is a value: the app derives
//! `Serialize` / `Deserialize` on it and the YAML is serde's. Rails' own `!ruby/object` wire format is Ruby-only.
use loco_orm::msgpack::wire::RailsYaml;
use loco_orm::types::Attr;
use loco_orm::zone::{with_zone, TimeZone, ZonedAttr};
use loco_orm::Coded;
use loco_orm_conformance::ar::assoc::xg::round_trip::Topic as RoundTripTopic;
use loco_orm_conformance::ar::assoc::xg::RoundTripContentTopic;
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["topics", "authors", "author_addresses", "posts"];

/// `Topic` with a time-zone-aware `written_on` (`with_timezone_config aware_attributes: true`).
#[model(table_name = "topics", wire)]
struct ZonedTopic {
    id: Id<ZonedTopic>,
    title: Option<String>,
    written_on: Option<Attr<ZonedAttr>>,
}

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
    let _cx = Cx::new(FIXTURES).await;
    let pacific = TimeZone::named("Pacific Time (US & Canada)").unwrap();
    with_zone(pacific, async {
        // `Topic.new(written_on: DateTime.now)`, with a time-zone-aware `written_on`.
        let now = chrono::NaiveDate::from_ymd_opt(2026, 12, 11)
            .unwrap()
            .and_hms_opt(1, 2, 3)
            .unwrap();
        let written_on = Attr::<ZonedAttr>::cast(now).unwrap();
        let topic = ZonedTopic::new().set(ZonedTopic::written_on, written_on);
        let text = RailsYaml::dump_binds::<ZonedTopic>(&topic.attribute_binds(), true);
        check_held(
            "L15",
            &["assert_nothing_raised"],
            text.is_ok_and(|t| t.contains("2026-12-11 01:02:03")),
        );
    })
    .await;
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

// Rails dumps an unsaved record to YAML and loads it as an unsaved record. A draft has no YAML form here.
#[tokio::test]
async fn yaml_serialization__test_new_records_remain_new_after_round_trip() {
    if loco_orm_conformance::oracle::known_gap(
        loco_orm_conformance::oracle::Dialect::Sqlite,
        "yaml-of-unsaved-changes",
    ) {
        return;
    }
    if loco_orm_conformance::oracle::known_gap(
        loco_orm_conformance::oracle::Dialect::Postgres,
        "yaml-of-unsaved-changes",
    ) {
        return;
    }
    unreachable!("the gap is built: check it here, or make the row `compile-fail` again (D4001)");
}

// Rails dumps a changed record to YAML with its old values and its changes. `Tracked` has no YAML form here.
#[tokio::test]
async fn yaml_serialization__test_yaml_encoding_keeps_mutations() {
    if loco_orm_conformance::oracle::known_gap(
        loco_orm_conformance::oracle::Dialect::Sqlite,
        "yaml-of-unsaved-changes",
    ) {
        return;
    }
    if loco_orm_conformance::oracle::known_gap(
        loco_orm_conformance::oracle::Dialect::Postgres,
        "yaml-of-unsaved-changes",
    ) {
        return;
    }
    unreachable!("the gap is built: check it here, or make the row `compile-fail` again (D4001)");
}
