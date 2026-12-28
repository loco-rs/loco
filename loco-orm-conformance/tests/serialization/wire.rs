//! `yaml_serialization_test.rb` (Rails' YAML format) and `message_pack_test.rb` (D2626): a `#[model(wire)]` record
//! written to and read from Rails' own wire formats (`loco_orm::msgpack::wire`).
use loco_orm::msgpack::wire::{
    MessagePackRecord, RailsYaml, EXT_BINARY, EXT_RECORD, EXT_TIME_OF_DAY,
};
use loco_orm_conformance::ar::assoc::xg::round_trip::Topic;
use loco_orm_conformance::ar::assoc::xg::WireBinary;
use loco_orm_conformance::oracle::{check_held, check_sequence_ids};
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["topics", "authors", "author_addresses", "posts"];

fn fixture(name: &str) -> String {
    std::fs::read_to_string(format!(
        "{}/tests/fixture_files/yaml_compat/{name}.yml",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// `assert_not_predicate topic, :new_record?`: saving the loaded record updates its row and adds none.
async fn is_stored(cx: &Cx, topic: &Topic) -> bool {
    let tx = cx.tx().await;
    let before = Topic::query().count().on(&tx).await.unwrap();
    let saved = topic
        .change()
        .set(Topic::title, Some("Saved again".to_owned()))
        .update()
        .on(&tx)
        .await;
    let after = Topic::query().count().on(&tx).await.unwrap();
    let row = Topic::find(topic.id).on(&tx).await.unwrap();
    saved.is_ok() && before == after && row.title.as_deref() == Some("Saved again")
}

#[tokio::test]
async fn yaml_serialization__test_a_yaml_version_is_provided_for_future_backwards_compat() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = Topic::find(1).on(&tx).await.unwrap();
    let text = RailsYaml::dump(&topic).unwrap();
    let doc: serde_yaml::Value = serde_yaml::from_str(&text).unwrap();
    check("L97", &doc["active_record_yaml_version"].as_u64());
}

#[tokio::test]
async fn yaml_serialization__test_deserializing_rails_v2_yaml() {
    let cx = Cx::new(FIXTURES).await;
    let topic = RailsYaml::load::<Topic>(&fixture("rails_v2")).unwrap();
    check_held("L103", &["refute_predicate"], is_stored(&cx, &topic).await);
    check("L104", &topic.id.get());
    check("L105", &topic.title);
    check("L106", &topic.content.0);
}

#[tokio::test]
async fn yaml_serialization__test_deserializing_rails_v1_mysql_yaml() {
    let cx = Cx::new(FIXTURES).await;
    let topic = RailsYaml::load::<Topic>(&fixture("rails_v1_mysql")).unwrap();
    check_held("L112", &["refute_predicate"], is_stored(&cx, &topic).await);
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

/// `roundtrip(record).attributes` of a new record: its attributes, `None` when they are not those of `record`.
fn round_trip_unsaved<M: loco_orm::Model>(
    record: &loco_orm::write::Unsaved<M>,
) -> Option<serde_json::Value> {
    let bytes = MessagePackRecord::dump_unsaved(record).unwrap();
    let read = MessagePackRecord::load_unsaved::<M>(&bytes).unwrap();
    let same = read.attributes() == record.attributes();
    same.then(|| loco_orm_conformance::ser::record_of::<M>(read.__binds())["attributes"].take())
}

#[tokio::test]
async fn message_pack__test_enshrines_type_ids() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // A topic holds a time of day (`bonus_time`); a `Binary` holds binary data: between them the three types.
    let topic = Topic::find(1).on(&tx).await.unwrap();
    let binary = WireBinary::new()
        .set(WireBinary::data, b"data".to_vec())
        .create()
        .on(&tx)
        .await
        .unwrap();
    let mut types = MessagePackRecord::extension_types(&MessagePackRecord::dump(&topic).unwrap());
    types.extend(MessagePackRecord::extension_types(
        &MessagePackRecord::dump(&binary).unwrap(),
    ));
    types.sort_unstable();
    types.dedup();
    let named: serde_json::Map<String, serde_json::Value> = types
        .iter()
        .map(|&kind| {
            let class = match kind {
                EXT_TIME_OF_DAY => "ActiveRecord::Type::Time::Value",
                EXT_BINARY => "ActiveModel::Type::Binary::Data",
                EXT_RECORD => "ActiveRecord::Base",
                _ => "unknown",
            };
            (kind.to_string(), serde_json::json!({ "__class": class }))
        })
        .collect();
    check("L28", &serde_json::Value::Object(named));
}

#[tokio::test]
async fn message_pack__test_roundtrips_binary_attribute() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let binary = WireBinary::new()
        .set(WireBinary::data, b"\x04\x08I\"\tdata\x06:\x06ET".to_vec())
        .new_record(&tx)
        .await
        .unwrap();
    check("L68", &round_trip_unsaved(&binary));
}

#[tokio::test]
async fn message_pack__test_roundtrips_time_attribute() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = Topic::new()
        .set(
            Topic::bonus_time,
            loco_orm::types::cast::time("09:30:00").unwrap(),
        )
        .new_record(&tx)
        .await
        .unwrap();
    check("L73", &round_trip_unsaved(&topic));
}

/// `Post`, `Author` and `Comment` of `message_pack_test.rb`.
#[model(table_name = "posts", wire)]
#[belongs_to(author: WireAuthor)]
#[has_many(comments: WireComment, foreign_key = post_id)]
pub struct WirePost {
    pub id: Id<WirePost>,
    pub author_id: Option<Id<WireAuthor>>,
    pub title: String,
    pub body: String,
}

#[model(table_name = "authors", wire)]
pub struct WireAuthor {
    pub id: Id<WireAuthor>,
    pub name: String,
}

#[model(table_name = "comments", wire)]
#[belongs_to(author: WireAuthor)]
pub struct WireComment {
    pub id: Id<WireComment>,
    pub post_id: Id<WirePost>,
    pub author_id: Option<Id<WireAuthor>>,
    pub body: String,
}

/// A post with its author, and `comments` rows of it, the second by the post's author.
async fn post_with_author(tx: &loco_orm::Transaction<'_>, comments: usize) -> Id<WirePost> {
    let author = WireAuthor::new()
        .set(WireAuthor::name, "An Author")
        .create()
        .on(tx)
        .await
        .unwrap();
    let post = WirePost::new()
        .set(WirePost::title, "A Title")
        .set(WirePost::body, "A body.")
        .set(WirePost::author_id, author.id)
        .create()
        .on(tx)
        .await
        .unwrap();
    for (body, by) in [("A comment.", None), ("Another comment.", Some(author.id))]
        .into_iter()
        .take(comments)
    {
        WireComment::new()
            .set(WireComment::post_id, post.id)
            .set(WireComment::author_id, by)
            .set(WireComment::body, body)
            .create()
            .on(tx)
            .await
            .unwrap();
    }
    post.id
}

/// The document holds the loaded associations too: L41 to L45 compare the post, its author, its comments and their
/// authors. The records are values, so L47 to L49 (`assert_same`) are the equality of the copies. Dumping and loading
/// send no statement.
#[tokio::test]
async fn message_pack__test_roundtrips_record_and_cached_associations() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let id = post_with_author(&tx, 2).await;
    let post = WirePost::query()
        .includes(WirePost::author)
        .includes(WirePost::comments.includes(WireComment::author))
        .find(id)
        .on(&tx)
        .await
        .unwrap();
    let mut read = [post.clone()];
    let ((), sql) = loco_orm_conformance::sql::capture(async {
        read[0] = MessagePackRecord::load(&MessagePackRecord::dump(&post).unwrap()).unwrap();
    })
    .await;
    let [read] = read;
    let same = *read == *post
        && read.author() == post.author()
        && read.comments().len() == 2
        && read
            .comments()
            .iter()
            .zip(post.comments())
            .all(|(read, old)| **read == **old && read.author() == old.author())
        && read.comments()[1].author() == read.author();
    check("L38", &same.then_some(sql.statements.len()));
}

/// `create_author!` on a new post saves the post with its author: Rails recorded `new_record?` as false for both. `load`
/// answers stored records alone, so the loaded post and author are not new by their type.
#[tokio::test]
async fn message_pack__test_roundtrips_new_record_status() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let id = post_with_author(&tx, 0).await;
    let post = WirePost::query()
        .includes(WirePost::author)
        .find(id)
        .on(&tx)
        .await
        .unwrap();
    let mut read = [post.clone()];
    let ((), sql) = loco_orm_conformance::sql::capture(async {
        read[0] = MessagePackRecord::load(&MessagePackRecord::dump(&post).unwrap()).unwrap();
    })
    .await;
    let same = *read[0] == *post && read[0].author() == post.author() && post.author().is_some();
    check("L56", &same.then_some(sql.statements.len()));
}

#[tokio::test]
async fn message_pack__test_raises_activesupport_messagepack_missingclasserror_if_record_class_no_longer_exists(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = Topic::find(1).on(&tx).await.unwrap();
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
        .set(RoundTripContentTopic::content, Coded(myobj.clone()))
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L737", &topic.content.0);
}

/// `Topic.new(id: 1)` with `written_on = "Jan 01 00:00:00 2014"`. Rails recorded midnight UTC: `Topic` was not zone-aware in
/// this run, so the text is cast by the plain datetime type and the zone of the block changes nothing.
#[tokio::test]
async fn attribute_methods__test_yaml_dumping_a_record_with_time_zone_aware_attribute() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let pacific = loco_orm::zone::TimeZone::named("Pacific Time (US & Canada)").unwrap();
    loco_orm::zone::with_zone(pacific, async {
        let record = Topic::new()
            .set(Topic::id, Id::new(1))
            .assign(Topic::written_on, "Jan 01 00:00:00 2014")
            .unwrap()
            .new_record(&tx)
            .await
            .unwrap();
        let payload = RailsYaml::dump_unsaved(&record).unwrap();
        let loaded = RailsYaml::load_unsaved::<Topic>(&payload).unwrap();
        // Records are equal by class and id.
        check("L901", &(loaded == record).then_some(loaded));
    })
    .await;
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

// ---- coders/yaml_column_test.rb: classes a column's YAML may hold ---------------------------------
// Rails' options (`permitted_classes:`, `unsafe_load:` and the two global settings) say which Ruby classes a document may
// build. `Yaml<T>` builds a `T` and nothing else, so there is no such option: a time or a symbol is text to a column that
// holds any document, a tag that names a class is refused, and a document of another shape than `T` fails the read.

async fn set_content(tx: &impl loco_orm::Primary, yaml: &str) {
    loco_orm::raw::execute(&format!(
        "UPDATE topics SET content = '{yaml}' WHERE id = 1"
    ))
    .run()
    .on(tx)
    .await
    .unwrap();
}

const TIME_YAML: &str = "--- 2026-12-11 12:00:00.000000000 +00:00\n";
const SYMBOL_YAML: &str = "--- :somesymbol\n";
const MISSING_CLASS_YAML: &str = "--- !ruby/object:DoesNotExistAndShouldntEver {}\n";

#[tokio::test]
async fn coders__yaml_column__test_load_doesnt_handle_undefined_class_or_module() {
    use loco_orm_conformance::ar::assoc::xq::YamlTopic;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    set_content(&tx, MISSING_CLASS_YAML).await;
    check("L71", &YamlTopic::find(1).on(&tx).await.map(|_| true));
}

#[tokio::test]
async fn coders__yaml_column__test_load_doesnt_handle_undefined_class_or_module_2() {
    use loco_orm_conformance::ar::assoc::xq::YamlTopic;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    set_content(&tx, MISSING_CLASS_YAML).await;
    check("L155", &YamlTopic::find(1).on(&tx).await.map(|_| true));
}

/// `coder.load` of a time and of a symbol, with a coder that takes any document.
fn loads_time_and_symbol() -> bool {
    use loco_orm::Codec;
    let time = Yaml::<serde_json::Value>::load(Some(TIME_YAML));
    let symbol = Yaml::<serde_json::Value>::load(Some(SYMBOL_YAML));
    time.is_ok() && symbol.is_ok()
}

/// `ActiveRecord.yaml_column_permitted_classes = [Symbol, Time]` has no counterpart: nothing has to be permitted.
#[tokio::test]
async fn coders__yaml_column__test_yaml_column_permitted_classes_are_consumed_by_safe_load() {
    let _cx = Cx::new(FIXTURES).await;
    check_held("L96", &["assert_nothing_raised"], loads_time_and_symbol());
}

/// `permitted_classes: [Time]` has no counterpart: nothing has to be permitted.
#[tokio::test]
async fn coders__yaml_column__test_yaml_column_permitted_classes_option() {
    let _cx = Cx::new(FIXTURES).await;
    check_held("L120", &["assert_nothing_raised"], loads_time_and_symbol());
}

/// `unsafe_load: true` has no counterpart: no document can build an object.
#[tokio::test]
async fn coders__yaml_column__test_yaml_column_unsafe_load_option() {
    let _cx = Cx::new(FIXTURES).await;
    check_held("L134", &["assert_nothing_raised"], loads_time_and_symbol());
}

/// `unsafe_load: false` has no counterpart, so a time is refused by a column whose type is not one: a list of strings.
#[tokio::test]
async fn coders__yaml_column__test_yaml_column_override_unsafe_load_option() {
    use loco_orm_conformance::ar::assoc::xg::TagsTopic;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    set_content(&tx, TIME_YAML).await;
    check("L147", &TagsTopic::find(1).on(&tx).await.map(|_| true));
}

/// The column `Author.select` adds.
#[derive(Row, serde::Serialize, serde::Deserialize)]
struct PostsCount {
    posts_count: i64,
}

/// `Author.select("authors.*, count(posts.id) as posts_count").joins(:posts).group("authors.id").first`.
#[tokio::test]
async fn yaml_serialization__test_types_of_virtual_columns_are_not_changed_on_round_trip() {
    use loco_orm::raw::WithValues;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = loco_orm::raw::query::<WithValues<WireAuthor, PostsCount>>(
        "SELECT authors.*, count(posts.id) AS posts_count FROM authors \
         INNER JOIN posts ON posts.author_id = authors.id \
         GROUP BY authors.id ORDER BY authors.id ASC LIMIT 1",
    )
    .one()
    .on(&tx)
    .await
    .unwrap();
    let text = RailsYaml::dump_with_values(&author).unwrap();
    let dumped = RailsYaml::load_with_values::<WireAuthor, PostsCount>(&text).unwrap();
    check("L89", &author.values.posts_count);
    check("L90", &dumped.values.posts_count);
}

/// `Topic` before `serialize :group`: the column is text.
#[model(table_name = "topics")]
struct PlainGroupTopic {
    id: Id<PlainGroupTopic>,
    #[column(name = "group")]
    group_: Option<String>,
}

/// `Topic` with `serialize :group, coder: JSON`. Only the test below uses it, so its threads are the first to do so.
#[model(table_name = "topics")]
struct JsonGroupTopic {
    id: Id<JsonGroupTopic>,
    #[column(name = "group")]
    group_: Option<Coded<loco_orm::JsonText>>,
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn serialized_attribute__test_serialized_attribute_works_under_concurrent_initial_access() {
    let cx = Cx::isolated_file(&[]).await;
    let topic = PlainGroupTopic::new().create().on(cx.db()).await.unwrap();
    topic
        .change()
        .set(PlainGroupTopic::group_, Some("1".to_owned()))
        .update()
        .on(cx.db())
        .await
        .unwrap();
    let id = *topic.id.get();
    let start = std::sync::Arc::new(tokio::sync::Barrier::new(4));
    let threads: Vec<_> = (0..4)
        .map(|_| {
            let (db, start) = (cx.db().clone(), start.clone());
            tokio::spawn(async move {
                start.wait().await;
                let topic = JsonGroupTopic::find(id).on(&db).await.unwrap();
                topic.group_.map(|group| group.0)
            })
        })
        .collect();
    let mut read = Vec::new();
    for thread in threads {
        read.push(thread.await.unwrap());
    }
    check("L592", &read);
}
