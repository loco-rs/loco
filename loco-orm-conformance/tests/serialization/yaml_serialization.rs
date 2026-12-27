//! `yaml_serialization_test.rb` (D2624): a record dumped to YAML and loaded back. A model is a value: the app derives
//! `Serialize` / `Deserialize` on it and the YAML is serde's. Rails' own `!ruby/object` wire format is Ruby-only.
use loco_orm::msgpack::wire::RailsYaml;
use loco_orm::types::{Attr, IntegerAttr};
use loco_orm::write::tracked::Tracked;
use loco_orm::zone::{with_zone, TimeZone, ZonedAttr};
use loco_orm::Coded;
use loco_orm::NewRow;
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

/// `Topic.select("title")`: the model of a topic without its key.
#[model(table_name = "topics", wire, primary_key = none, ignored_columns)]
struct TitleOnly {
    title: Option<String>,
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
    let content = Coded(serde_json::json!({"omg": "lol"}));
    let topic = RoundTripContentTopic::new().set(RoundTripContentTopic::content, content);
    let topic = topic.unsaved(cx.db()).await.unwrap();
    let text = RailsYaml::dump_unsaved(&topic).unwrap();
    let t = RailsYaml::load_unsaved::<RoundTripContentTopic>(&text).unwrap();
    check("L30", &t.get(RoundTripContentTopic::content).map(|c| c.0));
}

#[tokio::test]
async fn yaml_serialization__test_active_record_relation_serialization() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `[Topic.all].to_yaml` writes the relation's records. A `Query` has no YAML of its own, so its rows are what is
    // written here.
    let all = RoundTripTopic::query().all().on(&tx).await.unwrap();
    let texts = all.iter().map(RailsYaml::dump);
    check_held(
        "L48",
        &["assert_nothing_raised"],
        texts.collect::<loco_orm::Result<Vec<_>>>().is_ok(),
    );
}

#[tokio::test]
async fn yaml_serialization__test_cast_types_are_not_changed_on_round_trip() {
    let cx = Cx::new(FIXTURES).await;
    // `Topic.new(parent_id: "123")`: the column is an integer, the text is cast.
    let parent_id = Attr::<IntegerAttr<i32>>::cast("123").unwrap();
    let topic = RoundTripTopic::new()
        .set(RoundTripTopic::content, Coded(String::new()))
        .set(
            RoundTripTopic::parent_id,
            parent_id.map(|id| i32::try_from(id.0).unwrap()),
        );
    let topic = topic.unsaved(cx.db()).await.unwrap();
    check("L61", &topic.get(RoundTripTopic::parent_id));
    let text = RailsYaml::dump_unsaved(&topic).unwrap();
    let t = RailsYaml::load_unsaved::<RoundTripTopic>(&text).unwrap();
    check("L62", &t.get(RoundTripTopic::parent_id));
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

/// `Author` in Rails' YAML.
#[model(table_name = "authors", wire)]
struct WireAuthor {
    id: Id<WireAuthor>,
    name: String,
}

/// A new record is `Unsaved`, a stored one the model: each document loads as what it was, and as nothing else.
#[tokio::test]
async fn yaml_serialization__test_new_records_remain_new_after_round_trip() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let still_new = |text: &str| RailsYaml::load_unsaved::<RoundTripTopic>(text).is_ok();
    let stored = |text: &str| RailsYaml::load::<RoundTripTopic>(text).is_ok();
    let rows = async || RoundTripTopic::query().count().on(&tx).await.unwrap();
    let before = rows().await;

    let new = RoundTripTopic::new().set(RoundTripTopic::content, Coded(String::new()));
    let topic = new.clone().unsaved(&tx).await.unwrap();
    check_held("L68", &["assert_predicate"], rows().await == before);
    let text = RailsYaml::dump_unsaved(&topic).unwrap();
    check_held("L69", &["assert_predicate"], still_new(&text));

    let topic = new.create().on(&tx).await.unwrap();
    let text = RailsYaml::dump(&topic).unwrap();
    check("L73", &(rows().await == before));
    check("L74", &(still_new(&text) || !stored(&text)));

    // `Topic.select("title").last`: a loaded record without its id.
    let topic = TitleOnly::query()
        .all()
        .on(&tx)
        .await
        .unwrap()
        .pop()
        .unwrap();
    let text = RailsYaml::dump(&topic).unwrap();
    let is_new = RailsYaml::load_unsaved::<TitleOnly>(&text).is_ok();
    // A row that was read is a `TitleOnly`, one that was not saved an `Unsaved<TitleOnly>`.
    check("L78", &is_new);
    let loaded = RailsYaml::load::<TitleOnly>(&text);
    check(
        "L79",
        &loaded.map_or(true, |loaded| loaded.title != topic.title),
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
