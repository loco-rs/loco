//! `yaml_serialization_test.rb` (D2624): a record dumped to Rails' YAML (`RailsYaml`) and loaded back.
use loco_orm::msgpack::wire::RailsYaml;
use loco_orm::types::Attr;
use loco_orm::write::tracked::Tracked;
use loco_orm::zone::{with_zone, TimeZone, ZonedAttr};
use loco_orm::Coded;
use loco_orm::NewRow;
use loco_orm_conformance::ar::assoc::xg::round_trip::Topic as RoundTripTopic;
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

/// `Topic` whose `content` is a serialized Hash (`serialize :content`).
#[model(table_name = "topics", wire)]
struct HashTopic {
    id: Id<HashTopic>,
    content: Coded<Yaml<serde_json::Value>>,
}

/// `yaml_load(YAML.dump(topic))` of a stored record.
fn round_trip(topic: &RoundTripTopic) -> RoundTripTopic {
    let text = RailsYaml::dump(topic).unwrap_or_else(|e| panic!("dump: {e}"));
    RailsYaml::load(&text).unwrap_or_else(|e| panic!("load: {e}"))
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
    let t = round_trip(&topic);
    check("L25", &shown(&t));
}

/// `YAML` is `Psych` in Ruby, so this is `test_roundtrip` again.
#[tokio::test]
async fn yaml_serialization__test_psych_roundtrip() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = RoundTripTopic::find(1).on(&tx).await.unwrap();
    check("L35", &shown(&topic));
    let t = round_trip(&topic);
    check("L37", &shown(&t));
}

#[tokio::test]
async fn yaml_serialization__test_roundtrip_serialized_column() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = HashTopic::new()
        .set(
            HashTopic::content,
            Coded(serde_json::json!({ "omg": "lol" })),
        )
        .unsaved(&tx)
        .await
        .unwrap();
    let text = RailsYaml::dump_unsaved(&topic).unwrap();
    let t = RailsYaml::load_unsaved::<HashTopic>(&text).unwrap();
    check("L30", &t.get(HashTopic::content).map(|c| c.0));
}

/// `[Topic.all].to_yaml`: the rows of the query are written as a list of records.
#[tokio::test]
async fn yaml_serialization__test_active_record_relation_serialization() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let all = RoundTripTopic::query().all().on(&tx).await.unwrap();
    let text = RailsYaml::dump_list(&all).unwrap();
    let read = RailsYaml::load_list::<RoundTripTopic>(&text).unwrap();
    check_held(
        "L48",
        &["assert_nothing_raised"],
        !all.is_empty() && read == all,
    );
}

/// `Topic.new(parent_id: "123")`: the text is cast to the column's integer.
#[tokio::test]
async fn yaml_serialization__test_cast_types_are_not_changed_on_round_trip() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = RoundTripTopic::new()
        .assign(RoundTripTopic::parent_id, "123")
        .unwrap()
        .new_record(&tx)
        .await
        .unwrap();
    check("L61", &topic.get(RoundTripTopic::parent_id));
    let text = RailsYaml::dump_unsaved(&topic).unwrap();
    let t = RailsYaml::load_unsaved::<RoundTripTopic>(&text).unwrap();
    check("L62", &t.get(RoundTripTopic::parent_id));
}

#[tokio::test]
async fn yaml_serialization__test_yaml_encoding_keeps_false_values() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut topic = Tracked::new(RoundTripTopic::find(1).on(&tx).await.unwrap());
    topic.approved = Some(false);
    let text = RailsYaml::dump_tracked(&topic).unwrap();
    let dumped = RailsYaml::load_tracked::<RoundTripTopic>(&text).unwrap();
    check("L149", &dumped.approved);
}

/// `Author` in Rails' YAML.
#[model(table_name = "authors", wire)]
struct WireAuthor {
    id: Id<WireAuthor>,
    name: String,
}

/// `new_record` of a record, as the record writes it.
fn is_new(document: &str) -> bool {
    let document: serde_yaml::Value = serde_yaml::from_str(document).unwrap();
    document["new_record"].as_bool().unwrap()
}

/// A new record is `Unsaved`, a stored one the model: each document loads as what it was, and as nothing else.
#[tokio::test]
async fn yaml_serialization__test_new_records_remain_new_after_round_trip() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let still_new = |text: &str| RailsYaml::load_unsaved::<RoundTripTopic>(text).is_ok();
    let stored = |text: &str| RailsYaml::load::<RoundTripTopic>(text).is_ok();

    let new = RoundTripTopic::new().set(RoundTripTopic::content, Coded(String::new()));
    let topic = new.clone().unsaved(&tx).await.unwrap();
    let text = RailsYaml::dump_unsaved(&topic).unwrap();
    check_held("L68", &["assert_predicate"], is_new(&text));
    check_held("L69", &["assert_predicate"], still_new(&text));

    let topic = new.create().on(&tx).await.unwrap();
    let text = RailsYaml::dump(&topic).unwrap();
    check("L73", &is_new(&text));
    check("L74", &(still_new(&text) || !stored(&text)));

    // `Topic.select("title").last`: a loaded record without its id.
    let topic = RoundTripTopic::query()
        .order(RoundTripTopic::id.desc())
        .limit(1)
        .select_partial(RoundTripTopic::title)
        .one()
        .on(&tx)
        .await
        .unwrap();
    let text = RailsYaml::dump_partial(&topic).unwrap();
    let read = RailsYaml::load_partial::<RoundTripTopic>(&text).unwrap();
    check(
        "L78",
        &(is_new(&text) || topic.read(RoundTripTopic::id).is_some()),
    );
    let same = read.attribute_names() == topic.attribute_names()
        && read.read(RoundTripTopic::title) == topic.read(RoundTripTopic::title)
        && read.read(RoundTripTopic::id).is_none();
    check(
        "L79",
        &(is_new(&RailsYaml::dump_partial(&read).unwrap()) || !same),
    );
}

/// `author.name = "Sean"` on a tracked record: the change goes through the document.
#[tokio::test]
async fn yaml_serialization__test_yaml_encoding_keeps_mutations() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = WireAuthor::query()
        .order(WireAuthor::id.asc())
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let mut author = Tracked::new(author);
    author.name = "Sean".to_owned();
    let dumped =
        RailsYaml::load_tracked::<WireAuthor>(&RailsYaml::dump_tracked(&author).unwrap()).unwrap();
    check("L139", &dumped.name);
    check("L140", &dumped.original().name);
    // Every column that is still a change, with the author's name before and after.
    let changes: serde_json::Map<_, _> = dumped
        .changes()
        .iter()
        .map(|(column, _, _)| {
            let names = serde_json::json!([dumped.original().name, dumped.name]);
            ((*column).to_owned(), names)
        })
        .collect();
    check("L141", &serde_json::Value::Object(changes));
}
