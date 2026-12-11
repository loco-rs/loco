//! `yaml_serialization_test.rb` (Rails' YAML format) and `message_pack_test.rb` (D2626): a `#[model(wire)]` record
//! written to and read from Rails' own wire formats (`loco_orm::msgpack::wire`).
use loco_orm::msgpack::wire::{
    MessagePackRecord, RailsYaml, EXT_BINARY, EXT_RECORD, EXT_TIME_OF_DAY,
};
use loco_orm_conformance::ar::assoc::xg::round_trip::Topic;
use loco_orm_conformance::ar::assoc::xg::WireBinary;
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["topics", "authors", "author_addresses", "posts"];

fn fixture(name: &str) -> String {
    std::fs::read_to_string(format!(
        "{}/tests/fixture_files/yaml_compat/{name}.yml",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap_or_else(|e| panic!("{name}: {e}"))
}

#[tokio::test]
async fn yaml_serialization__test_a_yaml_version_is_provided_for_future_backwards_compat() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = Topic::find(1, &tx).await.unwrap();
    let text = RailsYaml::dump(&topic).unwrap();
    let doc: serde_yaml::Value = serde_yaml::from_str(&text).unwrap();
    check("L97", &doc["active_record_yaml_version"].as_u64());
}

#[tokio::test]
async fn yaml_serialization__test_deserializing_rails_v2_yaml() {
    let _cx = Cx::new(FIXTURES).await;
    let topic = RailsYaml::load::<Topic>(&fixture("rails_v2")).unwrap();
    check("L104", &topic.id.get());
    check("L105", &topic.title);
    check("L106", &topic.content.0);
}

#[tokio::test]
async fn yaml_serialization__test_deserializing_rails_v1_mysql_yaml() {
    let _cx = Cx::new(FIXTURES).await;
    let topic = RailsYaml::load::<Topic>(&fixture("rails_v1_mysql")).unwrap();
    check("L113", &topic.id.get());
    check("L114", &topic.title);
    check("L115", &topic.content.0);
}

#[tokio::test]
async fn yaml_serialization__test_deserializing_rails_41_yaml() {
    let _cx = Cx::new(FIXTURES).await;
    let loaded = RailsYaml::load::<Topic>(&fixture("rails_4_1_no_symbol"));
    let message = loaded.as_ref().err().map(|e| match e {
        loco_orm::Error::Configuration(message) => message.clone(),
        other => other.to_string(),
    });
    check("L119", &loaded.map(|_| true));
    check("L123", &message);
}

#[tokio::test]
async fn yaml_serialization__test_deserializing_rails_4_2_0_yaml() {
    let _cx = Cx::new(FIXTURES).await;
    let loaded = RailsYaml::load::<Topic>(&fixture("rails_4_2_0"));
    let message = loaded.as_ref().err().map(|e| match e {
        loco_orm::Error::Configuration(message) => message.clone(),
        other => other.to_string(),
    });
    check("L127", &loaded.map(|_| true));
    check("L131", &message);
}

#[tokio::test]
async fn message_pack__test_enshrines_type_ids() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // A topic holds a time of day (`bonus_time`); a `Binary` holds binary data: between them the three types.
    let topic = Topic::find(1, &tx).await.unwrap();
    let binary = WireBinary::new()
        .data(b"data".to_vec())
        .create(&tx)
        .await
        .unwrap();
    let mut types = MessagePackRecord::extension_types(&MessagePackRecord::dump(&topic).unwrap());
    types.extend(MessagePackRecord::extension_types(
        &MessagePackRecord::dump(&binary).unwrap(),
    ));
    types.sort_unstable();
    types.dedup();
    check_held(
        "L28",
        &["assert_equal"],
        types == [EXT_TIME_OF_DAY, EXT_BINARY, EXT_RECORD],
    );
}

#[tokio::test]
async fn message_pack__test_roundtrips_binary_attribute() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let binary = WireBinary::new()
        .data(b"\x04\x08I\"\tdata\x06:\x06ET".to_vec())
        .create(&tx)
        .await
        .unwrap();
    let loaded =
        MessagePackRecord::load::<WireBinary>(&MessagePackRecord::dump(&binary).unwrap()).unwrap();
    check_held("L68", &["assert_equal"], loaded == binary);
}

#[tokio::test]
async fn message_pack__test_roundtrips_time_attribute() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = Topic::new()
        .content(Coded(String::new()))
        .bonus_time(chrono::NaiveTime::from_hms_opt(9, 30, 0).unwrap())
        .create(&tx)
        .await
        .unwrap();
    let loaded =
        MessagePackRecord::load::<Topic>(&MessagePackRecord::dump(&topic).unwrap()).unwrap();
    check_held("L73", &["assert_equal"], loaded == topic);
}

#[tokio::test]
async fn message_pack__test_roundtrips_record_and_cached_associations() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = Topic::find(1, &tx).await.unwrap();
    // Dumping and loading a record sends no statement.
    let (loaded, sql) = loco_orm_conformance::sql::capture(async {
        MessagePackRecord::load::<Topic>(&MessagePackRecord::dump(&topic).unwrap()).unwrap()
    })
    .await;
    check_held(
        "L38",
        &["assert_no_queries"],
        sql.statements.is_empty() && loaded == topic,
    );
}

#[tokio::test]
async fn message_pack__test_raises_activesupport_messagepack_missingclasserror_if_record_class_no_longer_exists(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = Topic::find(1, &tx).await.unwrap();
    let dumped = MessagePackRecord::dump_as("SomeLegacyClass", &topic).unwrap();
    check(
        "L81",
        &MessagePackRecord::load::<Topic>(&dumped).map(|_| true),
    );
}

#[tokio::test]
async fn attribute_methods__test_should_unserialize_attributes_for_frozen_records() {
    use loco_orm_conformance::ar::assoc::xg::RoundTripContentTopic;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let myobj = serde_json::json!({ "value1": "value2" });
    // A record is a value that is never changed in place, so it is always "frozen".
    let topic = RoundTripContentTopic::new()
        .content(Coded(myobj.clone()))
        .create(&tx)
        .await
        .unwrap();
    check("L737", &topic.content.0);
}

#[tokio::test]
async fn attribute_methods__test_yaml_dumping_a_record_with_time_zone_aware_attribute() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let record = Topic::new()
        .content(Coded(String::new()))
        .written_on(
            chrono::NaiveDate::from_ymd_opt(2014, 1, 1)
                .unwrap()
                .and_hms_opt(0, 0, 0)
                .unwrap(),
        )
        .create(&tx)
        .await
        .unwrap();
    let payload = RailsYaml::dump(&record).unwrap();
    let loaded = RailsYaml::load::<Topic>(&payload).unwrap();
    check_held("L901", &["assert_equal"], loaded == record);
}

#[tokio::test]
async fn yaml_serialization__test_psych_roundtrip_new_object() {
    let _cx = Cx::new(FIXTURES).await;
    // `Topic.new`: an unsaved record is its column values (it has no id yet).
    let binds = Topic::new().attribute_binds();
    check(
        "L42",
        &loco_orm_conformance::ser::record_of::<Topic>(binds.clone()),
    );
    let text = RailsYaml::dump_binds::<Topic>(&binds, true).unwrap();
    let back = RailsYaml::load_binds::<Topic>(&text).unwrap();
    check(
        "L44",
        &loco_orm_conformance::ser::record_of::<Topic>(back)["attributes"],
    );
}
