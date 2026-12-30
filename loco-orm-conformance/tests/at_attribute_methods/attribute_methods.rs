//! `attribute_methods_test.rb`.
//!
//! A record is a value and an unsaved one is the create shape (`Topic::new()`); the in-memory
//! reader of `Topic.new` is `shape.attribute(col)`, the reader of a stored row is `change()
//! .attribute(col)` or the field. `alias_attribute` is a second const of the column
//! (`AtTopic::heading`), so a read through an alias is a read through that const; the writer
//! of a column is its own setter (there is no setter by alias). `serialize :content` is
//! the `Coded<Yaml<..>>` column of `YamlTopic`.
use loco_orm::model::{Column, Model};
use loco_orm::write::tracked::Tracked;
use loco_orm::{Build, Coded, NewRow};
use loco_orm_conformance::ar::assoc::xq::YamlTopic;
use loco_orm_conformance::ar::assoc::DevelopersProject;
use loco_orm_conformance::fixtures;
use loco_orm_conformance::models::{BookIdentifier, Computer};
use loco_orm_conformance::oracle::{
    self, check_instants, check_passes, known_gap, unchecked, Dialect, Instants,
};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::ser;
use serde_json::{json, Value};

use crate::models::{AtCpkOrder, AtTopic, ToBeLoadedFirst, ToBeLoadedSecond};

/// `fixtures :topics, :developers, :companies, :computers, :book_identifiers`
/// (`attribute_methods_test.rb:29`).
const FIXTURES: &[&str] = &[
    "topics",
    "developers",
    "companies",
    "computers",
    "book_identifiers",
];

/// `read_attribute_for_database(name)` of a new record: the value its column is written with.
fn for_database<C: Column>(record: &Build<C::Model>, _column: C) -> Option<Value> {
    let columns = <C::Model as Model>::COLUMNS;
    let at = columns.iter().position(|column| column.name == C::NAME)?;
    record.attribute_binds().get(at).map(ser::bind)
}

/// `array.push(text)`
fn push(array: &mut Value, text: &str) {
    array.as_array_mut().expect("array").push(text.into());
}

#[tokio::test]
async fn attribute_methods__test_aliasing_id_attribute_allows_reading_the_column_value() {
    use loco_orm_conformance::ar::assoc::xq::{shouting, TitlePrimaryKeyTopic};

    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Topic.create(id: 123_456, title: "title").becomes(TitlePrimaryKeyTopic).id_value`: the
    // `id` column of a model keyed by its title.
    let topic: TitlePrimaryKeyTopic = shouting::Topic::new()
        .set(shouting::Topic::id, Id::new(123_456))
        .set(shouting::Topic::title, "title")
        .create()
        .on(&tx)
        .await
        .unwrap()
        .becomes()
        .unwrap();
    check(
        "L87",
        &topic.change().attribute(TitlePrimaryKeyTopic::topic_id),
    );
}

#[tokio::test]
async fn attribute_methods__test_aliasing_id_attribute_allows_reading_the_column_value_for_a_cpk_model(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Cpk::Order.create(id: [1, 123_456])`: `shop_id` 1, `id` 123_456.
    let order = AtCpkOrder::new()
        .set(AtCpkOrder::shop_id, 1)
        .set(AtCpkOrder::id, 123_456)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let id_value = order.change().attribute(AtCpkOrder::id_value);
    check("L93", &id_value);
    check("L94", &id_value);
}

#[tokio::test]
async fn attribute_methods__test_id_value_alias_returns_the_value_in_the_id_column_when_id_column_exists(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Topic.new.id_value`
    check("L99", &AtTopic::new().attribute(AtTopic::id_value));
    // `Topic.find(1).id_value`
    let topic = AtTopic::find(Id::new(fixtures::topics::FIRST))
        .on(&tx)
        .await
        .unwrap();
    check("L102", &topic.change().attribute(AtTopic::id_value));
}

#[tokio::test]
async fn attribute_methods__test_id_value_returns_the_value_in_the_id_value_column_when_id_value_column_exists(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `BookIdentifier.new.id_value`: the table has its own `id_value` column.
    check(
        "L107",
        &BookIdentifier::new().attribute(BookIdentifier::id_value),
    );
    // `BookIdentifier.find(1).id_value`, the value `book_identifiers(:awdr_isbn13)` has.
    let book_identifier = BookIdentifier::find(Id::new(1)).on(&tx).await.unwrap();
    check("L110", &book_identifier.id_value);
}

#[tokio::test]
async fn attribute_methods__test_id_value_alias_returns_id_column_only_for_composite_primary_key_models(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Cpk::Order.create(id: [1, 2])`
    let order = AtCpkOrder::new()
        .set(AtCpkOrder::shop_id, 1)
        .set(AtCpkOrder::id, 2)
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L122", &order.change().attribute(AtCpkOrder::id_value));
}

#[tokio::test]
async fn attribute_methods__test_boolean_attributes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `assert_not_predicate Topic.find(1), :approved?` records that the assertion held.
    let first = AtTopic::find(Id::new(fixtures::topics::FIRST))
        .on(&tx)
        .await
        .unwrap();
    check("L205", &!first.predicate(AtTopic::approved));
    let second = AtTopic::find(Id::new(fixtures::topics::SECOND))
        .on(&tx)
        .await
        .unwrap();
    check("L206", &second.predicate(AtTopic::approved));
}

#[tokio::test]
async fn attribute_methods__test_set_attributes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = AtTopic::find(Id::new(fixtures::topics::FIRST))
        .on(&tx)
        .await
        .unwrap();
    // `topic.attributes = { title: "Budget", author_name: "Jason" }; topic.save`
    let topic = topic
        .change()
        .set(AtTopic::title, "Budget")
        .set(AtTopic::author_name, "Jason")
        .update()
        .on(&tx)
        .await
        .unwrap();
    check("L213", &topic.title);
    check("L214", &topic.author_name);
    // The attribute the hash did not name is the stored one (`topics(:first)`).
    let stored = AtTopic::find(Id::new(fixtures::topics::FIRST))
        .on(&tx)
        .await
        .unwrap();
    check("L215", &stored.author_email_address);
}

#[tokio::test]
async fn attribute_methods__test_set_attributes_with_a_block() {
    let cx = Cx::new(FIXTURES).await;
    // `Topic.new do |t| t.title = "Budget"; t.author_name = "Jason" end`
    let topic = AtTopic::new()
        .set(AtTopic::title, "Budget")
        .set(AtTopic::author_name, "Jason");
    check("L234", &topic.attribute(AtTopic::title));
    check("L235", &topic.attribute(AtTopic::author_name));
    drop(cx);
}

#[tokio::test]
async fn attribute_methods__test_array_content() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `topic.content = %w( one two three ); topic.save`
    let topic = YamlTopic::new()
        .set(YamlTopic::content, Coded(json!(["one", "two", "three"])))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let found = YamlTopic::find(topic.id).on(&tx).await.unwrap();
    check("L281", &found.content.0);
}

#[tokio::test]
async fn attribute_methods__test_read_attribute_for_database() {
    let cx = Cx::new(FIXTURES).await;
    // `Topic.new(content: ["ok"]).read_attribute_for_database("content")`: what the write binds.
    let topic = YamlTopic::new().set(YamlTopic::content, Coded(json!(["ok"])));
    check("L314", &for_database(&topic, YamlTopic::content));
    drop(cx);
}

#[tokio::test]
async fn attribute_methods__test_read_attribute_for_database_with_aliased_attribute() {
    let cx = Cx::new(FIXTURES).await;
    // `Topic.new(title: "Hello").read_attribute_for_database(:heading)`
    let topic = AtTopic::new().set(AtTopic::title, "Hello");
    check("L319", &for_database(&topic, AtTopic::heading));
    drop(cx);
}

#[tokio::test]
async fn attribute_methods__test_hash_content() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `topic.content = { "one" => 1, "two" => 2 }; topic.save`
    let topic = YamlTopic::new()
        .set(YamlTopic::content, Coded(json!({ "one": 1, "two": 2 })))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let id = topic.id;
    let found = YamlTopic::find(id).on(&tx).await.unwrap();
    check("L356", &found.content.0["two"]);

    // `topic.content_will_change!; topic.content["three"] = 3; topic.save`
    let mut topic = Tracked::new(topic);
    topic.will_change(YamlTopic::content);
    topic.content.0["three"] = json!(3);
    topic.change().update().on(&tx).await.unwrap();
    let found = YamlTopic::find(id).on(&tx).await.unwrap();
    check("L362", &found.content.0["three"]);
}

#[tokio::test]
async fn attribute_methods__test_update_array_content() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `topic = Topic.new; topic.content = %w( one two three ); topic.content.push "four"`
    let mut topic = YamlTopic::new().unsaved(&tx).await.unwrap();
    topic.set(YamlTopic::content, Coded(json!(["one", "two", "three"])));
    topic.change_in_place(YamlTopic::content, |content| push(&mut content.0, "four"));
    check("L370", &topic.get(YamlTopic::content).map(|c| c.0));
    let topic = topic.into_build().create().on(&tx).await.unwrap();

    // `topic = Topic.find(topic.id); topic.content << "five"`
    let mut topic = YamlTopic::find(topic.id).on(&tx).await.unwrap();
    push(&mut topic.content.0, "five");
    check("L376", &topic.content.0);
}

#[tokio::test]
async fn attribute_methods__test_case_sensitive_attributes_hash() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Computer.first.attributes.keys.sort`
    let computer = Computer::query()
        .order(Computer::id.asc())
        .first()
        .on(&tx)
        .await
        .unwrap()
        .expect("a computer");
    let record = ser::record(&computer);
    let mut keys: Vec<String> = record["attributes"]
        .as_object()
        .expect("attributes")
        .keys()
        .cloned()
        .collect();
    keys.sort();
    check("L381", &keys);
}

#[tokio::test]
async fn attribute_methods__test_attributes_without_primary_key() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `klass.new.attributes.keys` of the keyless `developers_projects`.
    let model = DevelopersProject::new().unsaved(&tx).await.unwrap();
    let names: Vec<&str> = (model.attributes().iter()).map(|(name, _)| *name).collect();
    check("L389", &names);
    // `klass.new.has_attribute?("id")`: every record of a model has the same attributes.
    check("L390", &DevelopersProject::has_attribute("id"));
}

#[tokio::test]
async fn attribute_methods__test_hashes_are_not_mangled() {
    let cx = Cx::new(FIXTURES).await;
    let content = |topic: &Build<YamlTopic>| topic.attribute(YamlTopic::content).map(|c| c.0);
    // `Topic.new("title" => "New Topic", "content" => { "key" => "First value" })`
    let topic = YamlTopic::new()
        .set(YamlTopic::title, "New Topic")
        .set(YamlTopic::content, Coded(json!({ "key": "First value" })));
    check("L398", &topic.attribute(YamlTopic::title));
    check("L399", &content(&topic));
    // `topic.attributes = { "title" => "AnotherTopic", "content" => { "key" => "Second value" } }`
    let topic = topic
        .set(YamlTopic::title, "AnotherTopic")
        .set(YamlTopic::content, Coded(json!({ "key": "Second value" })));
    check("L402", &topic.attribute(YamlTopic::title));
    check("L403", &content(&topic));
    drop(cx);
}

#[tokio::test]
async fn attribute_methods__test_create_through_factory() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Topic.create(title: "New Topic")`; Topic's `after_initialize`/`before_create` give the
    // address and `written_on`.
    let topic = AtTopic::new()
        .set(AtTopic::title, "New Topic")
        .set(AtTopic::author_email_address, "test@test.com")
        .set(AtTopic::written_on, chrono::Utc::now().naive_utc())
        .create()
        .on(&tx)
        .await
        .unwrap();
    let reloaded = AtTopic::find(topic.id).on(&tx).await.unwrap();
    check("L409", &(topic == reloaded).then_some(reloaded));
}

#[tokio::test]
async fn attribute_methods__test_write_attribute() {
    let cx = Cx::new(FIXTURES).await;
    // `topic.write_attribute :title, ..`, `topic[:title] = ..`: a column is named by its constant.
    let topic = AtTopic::new().set(AtTopic::title, "Still another topic");
    check("L415", &topic.attribute(AtTopic::title));
    let topic = topic.set(AtTopic::title, "Still another topic: part 2");
    check("L418", &topic.attribute(AtTopic::title));
    // The same with the string `"title"`: a record has no writer that takes a name.
    let _ = known_gap(Dialect::current(), "write-attribute-by-string");
    drop(cx);
}

#[tokio::test]
async fn attribute_methods__test_attribute_method_returns_false_if_the_table_does_not_exist() {
    let _cx = Cx::new(FIXTURES).await;
    // A model names its attributes itself, so it has them without the table too.
    let _ = known_gap(Dialect::current(), "attribute-names-of-missing-table");
}

#[tokio::test]
async fn attribute_methods__test_write_attribute_can_write_aliased_attributes_as_well() {
    let cx = Cx::new(FIXTURES).await;
    // `Topic.new(title: "Don't change the topic")`, then `write_attribute :heading, "New topic"`.
    let topic = AtTopic::new()
        .set(AtTopic::title, "Don't change the topic")
        .set(AtTopic::heading, "New topic");
    check("L431", &topic.attribute(AtTopic::title));
    drop(cx);
}

#[tokio::test]
async fn attribute_methods__test_write_attribute_allows_writing_to_aliased_attributes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = AtTopic::query()
        .order(AtTopic::id.asc())
        .first()
        .on(&tx)
        .await
        .unwrap()
        .expect("a topic");
    // `topic.update_columns(heading: "Hello!")`, then `topic.update(heading: "Hello!")`.
    let first = topic
        .change()
        .set(AtTopic::heading, "Hello!")
        .update_columns()
        .on(&tx)
        .await;
    let hello = |topic: &AtTopic| topic.title.as_deref() == Some("Hello!");
    check("L448", &first.as_ref().is_ok_and(hello));
    let second = first
        .unwrap()
        .change()
        .set(AtTopic::heading, "Hello!")
        .update()
        .on(&tx)
        .await;
    check("L449", &second.as_ref().is_ok_and(hello));
}

#[tokio::test]
async fn attribute_methods__test_read_attribute() {
    let cx = Cx::new(FIXTURES).await;
    // `topic.read_attribute("title")`, `topic["title"]`, `read_attribute(:title)`, `topic[:title]`.
    let topic = AtTopic::new().set(AtTopic::title, "Don't change the topic");
    check("L455", &topic.attribute(AtTopic::title));
    check("L456", &topic.attribute(AtTopic::title));
    check("L458", &topic.attribute(AtTopic::title));
    check("L459", &topic.attribute(AtTopic::title));
    drop(cx);
}

#[tokio::test]
async fn attribute_methods__test_read_attribute_can_read_aliased_attributes_as_well() {
    let cx = Cx::new(FIXTURES).await;
    // The same four reads, by the alias `heading`.
    let topic = AtTopic::new().set(AtTopic::title, "Don't change the topic");
    check("L465", &topic.attribute(AtTopic::heading));
    check("L466", &topic.attribute(AtTopic::heading));
    check("L468", &topic.attribute(AtTopic::heading));
    check("L469", &topic.attribute(AtTopic::heading));
    drop(cx);
}

/// `Computer.select(:id, :extendedWarranty).first`: only the selected columns are there.
#[tokio::test]
async fn attribute_methods__test_read_attribute_raises_activemodel_missingattributeerror_when_the_attribute_isn_t_selected(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let computer = Computer::query()
        .select_partial((Computer::id, Computer::extended_warranty))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check_err("L474", &computer.get(Computer::developer));
    check("L477", &computer.get(Computer::extended_warranty).unwrap());
    // A name that is no column reads as nil in Rails: `Computer::no_column_exists` does not compile.
    oracle::unchecked(
        "L478",
        &["assert_nothing_raised"],
        "a column the model does not have cannot be named",
    );
}

#[tokio::test]
async fn attribute_methods__test_write_nil_to_time_attribute() {
    use crate::zone::ZoneTopic;
    use loco_orm::zone::{with_zone, TimeZone};

    let _cx = Cx::new(FIXTURES).await;
    let pacific = TimeZone::named("Pacific Time (US & Canada)").unwrap();
    // `record.written_on = nil` on a zone-aware attribute that held a time.
    with_zone(pacific, async {
        let record = ZoneTopic::new()
            .set(
                ZoneTopic::written_on,
                loco_orm::types::Attr::cast("2008-01-01").unwrap(),
            )
            .set(ZoneTopic::written_on, None);
        check(
            "L781",
            &record.attribute(ZoneTopic::written_on).map(|t| t.0.utc()),
        );
    })
    .await;
}

#[tokio::test]
async fn attribute_methods__test_global_methods_are_overwritten() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    unchecked(
        "L1097",
        &["refute"],
        "Rails asks whether a method `system` stops it from defining the reader; a field needs no such question",
    );
    // `computer.system` of a new `computers` record is its (unset) column, not `Kernel#system`.
    let computer = Computer::new().unsaved(&tx).await.unwrap();
    check("L1099", &computer.get(Computer::system));
}

#[tokio::test]
async fn attribute_methods__test_attribute_names_on_a_new_record() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `@target.new.attribute_names`
    let model = AtTopic::new().unsaved(&tx).await.unwrap();
    let names: Vec<&str> = (model.attributes().iter()).map(|(name, _)| *name).collect();
    check("L1343", &names);
}

#[tokio::test]
async fn attribute_methods__test_attribute_names_on_a_queried_record() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `@target.last!`: the attributes the row holds, in table order.
    let row = AtTopic::query()
        .order(AtTopic::id.desc())
        .first()
        .on(&tx)
        .await
        .unwrap()
        .expect("a topic");
    let record = ser::record(&row);
    let held = record["attributes"].as_object().expect("attributes");
    let names: Vec<&str> = AtTopic::COLUMNS
        .iter()
        .map(|c| c.name)
        .filter(|n| held.contains_key(*n))
        .collect();
    check("L1349", &names);
}

#[tokio::test]
async fn attribute_methods__test_attribute_names_with_a_custom_select() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `@target.select("id").last!`: a row that carries only the selected column.
    let row = AtTopic::query()
        .order(AtTopic::id.desc())
        .select_partial(AtTopic::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .expect("a topic");
    check("L1355", &row.attribute_names());
    // `@target.column_names`: the table has more columns than the select named.
    let columns: Vec<&str> = AtTopic::COLUMNS.iter().map(|c| c.name).collect();
    check("L1357", &columns);
}

#[tokio::test]
async fn attribute_methods__test_write_attribute_does_not_raise_when_the_attribute_isn_t_selected()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `topic = Topic.select(:id).first; topic[:title] = "Hello!"`: the write adds the attribute.
    let mut topic = AtTopic::query()
        .order(AtTopic::id.asc())
        .select_partial(AtTopic::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .expect("a topic");
    topic.set(AtTopic::title, "Hello!".to_owned());
    check(
        "L443",
        &topic.get(AtTopic::title).expect("title was written"),
    );
}

#[tokio::test]
async fn attribute_methods__test_aliases_to_the_same_attribute_name_do_not_conflict_with_each_other(
) {
    let cx = Cx::new(FIXTURES).await;
    // `ToBeLoadedFirst.new(author_name: "author 1")`: `subject` is `author_name`.
    let first = ToBeLoadedFirst::new().set(ToBeLoadedFirst::author_name, "author 1");
    check("L1419", &first.attribute(ToBeLoadedFirst::subject));
    check("L1420", &first.attribute_change(ToBeLoadedFirst::subject));
    // `ToBeLoadedSecond.new(title: "foo")`: `subject` is `title`.
    let second = ToBeLoadedSecond::new().set(ToBeLoadedSecond::title, "foo");
    check("L1422", &second.attribute(ToBeLoadedSecond::subject));
    check("L1423", &second.attribute_change(ToBeLoadedSecond::subject));
    drop(cx);
}

/// `Time.current.utc.to_i` is the clock, so the recorded epochs are volatile: each value read back
/// is compared with the one written. In a zone the attribute is the zone-aware type over the same
/// column (`ZonedEpoch`), Rails' `TimeZoneConverter` around `EpochTimestamp`.
#[tokio::test]
async fn attribute_methods__test_time_zone_aware_custom_attributes() {
    use crate::models::{AtEpoch, AtZonedEpoch, EpochTimestamp, ZonedEpoch};
    use loco_orm::types::{Attr, AttributeType};
    use loco_orm::zone::{with_zone, TimeZone};
    use loco_orm_conformance::oracle::check_held;

    /// Whether the attribute's declared type is `T`.
    fn typed<T: 'static, A: AttributeType + 'static>(_: &Option<Attr<A>>) -> bool {
        std::any::TypeId::of::<T>() == std::any::TypeId::of::<A>()
    }

    let cx = Cx::new(&["minimalistics"]).await;
    let tx = cx.tx().await;
    let timestamp = chrono::Utc::now().timestamp();
    let cast = || Attr::cast(timestamp).unwrap().unwrap();

    let record_1 = AtEpoch::new()
        .set(AtEpoch::expires_at, cast())
        .create()
        .on(&tx)
        .await
        .unwrap();
    let epoch = |row: &AtEpoch| row.expires_at.as_ref().map(|a| a.0.and_utc().timestamp());
    check_held(
        "L999",
        &["assert_kind_of"],
        typed::<EpochTimestamp, _>(&record_1.expires_at),
    );
    check_passes("L1002", epoch(&record_1) == Some(timestamp));
    AtEpoch::insert_all([AtEpoch::new().set(AtEpoch::expires_at, cast())])
        .run()
        .on(&tx)
        .await
        .unwrap();
    let record_2 = AtEpoch::last().on(&tx).await.unwrap().unwrap();
    check_held("L1006", &["refute_equal"], record_1.id != record_2.id);
    check_passes("L1007", epoch(&record_2) == Some(timestamp));

    let pacific = TimeZone::named("Pacific Time (US & Canada)").unwrap();
    with_zone(pacific, async {
        let cast = || Attr::cast(timestamp).unwrap().unwrap();
        let epoch = |row: &AtZonedEpoch| {
            row.expires_at
                .as_ref()
                .filter(|a| a.0.time_zone() == pacific)
                .map(|a| a.0.utc().timestamp())
        };
        let record_1 = AtZonedEpoch::new()
            .set(AtZonedEpoch::expires_at, cast())
            .create()
            .on(&tx)
            .await
            .unwrap();
        check_held(
            "L1013",
            &["assert_kind_of"],
            typed::<ZonedEpoch, _>(&record_1.expires_at),
        );
        check_passes("L1016", epoch(&record_1) == Some(timestamp));
        AtZonedEpoch::insert_all([AtZonedEpoch::new().set(AtZonedEpoch::expires_at, cast())])
            .run()
            .on(&tx)
            .await
            .unwrap();
        let record_2 = AtZonedEpoch::last().on(&tx).await.unwrap().unwrap();
        check_held("L1020", &["refute_equal"], record_1.id != record_2.id);
        check_passes("L1021", epoch(&record_2) == Some(timestamp));
    })
    .await;
}

// ---- the attribute names and aliases of a model (D2621) -----------------------------------------

/// `attribute_names`.
fn names<M: loco_orm::__private::Model>() -> Vec<&'static str> {
    M::ATTRIBUTES.to_vec()
}

/// `attribute_aliases`: `{ alias => attribute }`.
fn aliases<M: loco_orm::__private::Model>() -> Value {
    Value::Object(
        M::ALIASES
            .iter()
            .map(|(a, t)| ((*a).to_owned(), Value::String((*t).to_owned())))
            .collect(),
    )
}

/// `aliases_by_attribute_name["id"]`: the aliases of one attribute.
fn aliases_of<M: loco_orm::__private::Model>(attribute: &str) -> Vec<&'static str> {
    M::ALIASES
        .iter()
        .filter(|(_, t)| *t == attribute)
        .map(|(a, _)| *a)
        .collect()
}

#[tokio::test]
async fn attribute_methods__test_id_value_alias_is_defined_if_id_column_exist() {
    let _cx = Cx::new(&[]).await;
    check("L54", &names::<AtTopic>());
    check("L55", &aliases::<AtTopic>());
}

#[tokio::test]
async fn attribute_methods__test_id_value_alias_does_not_accumulate_duplicates_when_table_name_is_reassigned(
) {
    let _cx = Cx::new(&[]).await;
    // Rails gives one class three table names in turn. A model has one table for good, so nothing could add a
    // second alias: this reads the lists of two models, the first one twice.
    let _ = aliases_of::<AtTopic>("id");
    let _ = aliases_of::<loco_orm_conformance::models::Author>("id");
    check("L70", &aliases_of::<AtTopic>("id"));
}

#[tokio::test]
async fn attribute_methods__test_id_value_alias_is_not_defined_if_id_value_column_exist() {
    let _cx = Cx::new(&[]).await;
    check("L79", &names::<BookIdentifier>());
    check("L80", &names::<BookIdentifier>());
    check("L81", &aliases::<BookIdentifier>());
}

#[tokio::test]
async fn attribute_methods__test_id_value_alias_is_not_defined_if_id_column_doesn_t_exist() {
    let _cx = Cx::new(&[]).await;
    check("L116", &aliases::<loco_orm_conformance::models::Keyboard>());
}

/// `attribute_method?(:title)`, `(:title=)`, `(:wibble)`, asked of the model's `AttributeMethods`.
#[tokio::test]
async fn attribute_methods__test_attribute_method() {
    let _cx = Cx::new(&[]).await;
    let methods = loco_orm::write::tracked::AttributeMethods::<AtTopic>::new();
    let method = |name: &str| methods.responds_to(name);
    check("L1330", &method("title"));
    check("L1331", &method("title="));
    check("L1332", &method("wibble"));
}
