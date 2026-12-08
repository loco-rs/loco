//! `attribute_methods_test.rb`.
//!
//! A record is a value and an unsaved one is the create shape (`Topic::new()`); the in-memory
//! reader of `Topic.new` is `shape.attribute(col)`, the reader of a stored row is `change()
//! .attribute(col)` or the field. `alias_attribute` is a second const of the column
//! (`AtTopic::heading`), so a read through an alias is a read through that const; the writer
//! of a column is its own setter (there is no setter by alias). `serialize :content` is the
//! JSON text of the text column, written and read by the port.
use loco_orm::raw;
use loco_orm_conformance::ar::assoc::DevelopersProject;
use loco_orm_conformance::fixtures;
use loco_orm_conformance::models::{BookIdentifier, Boolean, Computer, Developer};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::ser;
use serde_json::Value;

use crate::models::{AtCpkOrder, AtTopic, ToBeLoadedFirst, ToBeLoadedSecond, UserDefined};

/// `fixtures :topics, :developers, :companies, :computers, :book_identifiers`
/// (`attribute_methods_test.rb:29`).
const FIXTURES: &[&str] = &[
    "topics",
    "developers",
    "companies",
    "computers",
    "book_identifiers",
];

/// `topic.content = value; topic.save`: the document as the column's text.
fn doc<T: serde::Serialize>(value: &T) -> String {
    serde_json::to_string(value).expect("serialise")
}

/// `topic.content` of a stored or unsaved topic: the document the text holds.
fn read_doc<T: serde::de::DeserializeOwned>(text: Option<String>) -> Option<T> {
    text.and_then(|t| serde_json::from_str(&t).ok())
}

#[tokio::test]
async fn attribute_methods__test_aliasing_id_attribute_allows_reading_the_column_value() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Topic.create(id: 123_456, title: "title")`, then read through `alias_attribute :id_value, :id`
    // (`becomes(TitlePrimaryKeyTopic)` only re-keys the object; the column read is the same).
    let topic = AtTopic::new()
        .id(Id::new(123_456))
        .title("title")
        .create(&tx)
        .await
        .unwrap();
    check("L87", &topic.change().attribute(AtTopic::id_value));
}

#[tokio::test]
async fn attribute_methods__test_aliasing_id_attribute_allows_reading_the_column_value_for_a_cpk_model(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Cpk::Order.create(id: [1, 123_456])`: `shop_id` 1, `id` 123_456.
    let order = AtCpkOrder::new()
        .shop_id(1)
        .id(123_456)
        .create(&tx)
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
    let topic = AtTopic::find(Id::new(fixtures::topics::FIRST), &tx)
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
    let book_identifier = BookIdentifier::find(Id::new(1), &tx).await.unwrap();
    check("L110", &book_identifier.id_value);
}

#[tokio::test]
async fn attribute_methods__test_id_value_alias_returns_id_column_only_for_composite_primary_key_models(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Cpk::Order.create(id: [1, 2])`
    let order = AtCpkOrder::new()
        .shop_id(1)
        .id(2)
        .create(&tx)
        .await
        .unwrap();
    check("L122", &order.change().attribute(AtCpkOrder::id_value));
}

#[tokio::test]
async fn attribute_methods__test_boolean_attributes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `assert_not_predicate Topic.find(1), :approved?` records that the assertion held.
    let first = AtTopic::find(Id::new(fixtures::topics::FIRST), &tx)
        .await
        .unwrap();
    check("L205", &!first.approved.unwrap_or(false));
    let second = AtTopic::find(Id::new(fixtures::topics::SECOND), &tx)
        .await
        .unwrap();
    check("L206", &second.approved.unwrap_or(false));
}

#[tokio::test]
async fn attribute_methods__test_set_attributes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = AtTopic::find(Id::new(fixtures::topics::FIRST), &tx)
        .await
        .unwrap();
    // `topic.attributes = { title: "Budget", author_name: "Jason" }; topic.save`
    let topic = topic
        .change()
        .title("Budget")
        .author_name("Jason")
        .update(&tx)
        .await
        .unwrap();
    check("L213", &topic.title);
    check("L214", &topic.author_name);
    // The attribute the hash did not name is the stored one (`topics(:first)`).
    let stored = AtTopic::find(Id::new(fixtures::topics::FIRST), &tx)
        .await
        .unwrap();
    check("L215", &stored.author_email_address);
}

#[tokio::test]
async fn attribute_methods__test_set_attributes_with_a_block() {
    let cx = Cx::new(FIXTURES).await;
    // `Topic.new do |t| t.title = "Budget"; t.author_name = "Jason" end`
    let topic = AtTopic::new().title("Budget").author_name("Jason");
    check("L234", &topic.attribute(AtTopic::title));
    check("L235", &topic.attribute(AtTopic::author_name));
    drop(cx);
}

#[tokio::test]
async fn attribute_methods__test_array_content() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `topic.content = %w( one two three ); topic.save`
    let content = vec!["one", "two", "three"];
    let topic = AtTopic::new()
        .content(doc(&content))
        .create(&tx)
        .await
        .unwrap();
    let found = AtTopic::find(topic.id, &tx).await.unwrap();
    check("L281", &read_doc::<Vec<String>>(found.content));
}

#[tokio::test]
async fn attribute_methods__test_read_attribute_for_database_with_aliased_attribute() {
    let cx = Cx::new(FIXTURES).await;
    // `Topic.new(title: "Hello").read_attribute_for_database(:heading)`
    let topic = AtTopic::new().title("Hello");
    check("L319", &topic.attribute(AtTopic::heading));
    drop(cx);
}

#[tokio::test]
async fn attribute_methods__test_hash_content() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `topic.content = { "one" => 1, "two" => 2 }; topic.save`
    let content = serde_json::json!({ "one": 1, "two": 2 });
    let topic = AtTopic::new()
        .content(doc(&content))
        .create(&tx)
        .await
        .unwrap();
    let found = AtTopic::find(topic.id, &tx).await.unwrap();
    let stored: Option<Value> = read_doc(found.content);
    check(
        "L356",
        &stored
            .as_ref()
            .and_then(|v| v.get("two"))
            .and_then(Value::as_i64),
    );

    // `topic.content_will_change!; topic.content["three"] = 3; topic.save`
    let mut grown = stored.expect("document");
    grown["three"] = Value::from(3);
    topic
        .clone()
        .change()
        .will_change(AtTopic::content)
        .content(doc(&grown))
        .update(&tx)
        .await
        .unwrap();
    let found = AtTopic::find(topic.id, &tx).await.unwrap();
    let stored: Option<Value> = read_doc(found.content);
    check(
        "L362",
        &stored
            .as_ref()
            .and_then(|v| v.get("three"))
            .and_then(Value::as_i64),
    );
}

#[tokio::test]
async fn attribute_methods__test_update_array_content() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `topic.content = %w( one two three ); topic.content.push "four"`
    let mut content = vec!["one".to_owned(), "two".to_owned(), "three".to_owned()];
    content.push("four".to_owned());
    let draft = AtTopic::new().content(doc(&content));
    check(
        "L370",
        &read_doc::<Vec<String>>(draft.attribute(AtTopic::content)),
    );
    let topic = draft.create(&tx).await.unwrap();

    // `topic = Topic.find(topic.id); topic.content << "five"`
    let found = AtTopic::find(topic.id, &tx).await.unwrap();
    let mut content: Vec<String> = read_doc(found.content.clone()).expect("document");
    content.push("five".to_owned());
    let pending = found.change().content(doc(&content));
    check(
        "L376",
        &read_doc::<Vec<String>>(pending.attribute(AtTopic::content)),
    );
}

#[tokio::test]
async fn attribute_methods__test_case_sensitive_attributes_hash() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Computer.first.attributes.keys.sort`
    let computer = Computer::query()
        .order_by(Computer::id.asc())
        .first(&tx)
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
    // `klass.column_names` of the keyless `developers_projects`.
    let names: Vec<&str> = DevelopersProject::COLUMNS.iter().map(|c| c.name).collect();
    check("L389", &names);
    // `klass.new.has_attribute?("id")`
    check(
        "L390",
        &DevelopersProject::COLUMNS.iter().any(|c| c.name == "id"),
    );
    drop(cx);
}

#[tokio::test]
async fn attribute_methods__test_hashes_are_not_mangled() {
    let cx = Cx::new(FIXTURES).await;
    // `Topic.new("title" => "New Topic", "content" => { "key" => "First value" })`
    let first = serde_json::json!({ "key": "First value" });
    let topic = AtTopic::new().title("New Topic").content(doc(&first));
    check("L398", &topic.attribute(AtTopic::title));
    check(
        "L399",
        &read_doc::<Value>(topic.attribute(AtTopic::content)),
    );
    // `topic.attributes = { "title" => "AnotherTopic", "content" => { "key" => "Second value" } }`
    let second = serde_json::json!({ "key": "Second value" });
    let topic = topic.title("AnotherTopic").content(doc(&second));
    check("L402", &topic.attribute(AtTopic::title));
    check(
        "L403",
        &read_doc::<Value>(topic.attribute(AtTopic::content)),
    );
    drop(cx);
}

#[tokio::test]
async fn attribute_methods__test_create_through_factory() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Topic.create(title: "New Topic")`; Topic's `after_initialize`/`before_create` give the
    // address and `written_on`.
    let topic = AtTopic::new()
        .title("New Topic")
        .author_email_address("test@test.com")
        .written_on(chrono::Utc::now().naive_utc())
        .create(&tx)
        .await
        .unwrap();
    let reloaded = AtTopic::find(topic.id, &tx).await.unwrap();
    check("L409", &reloaded);
}

#[tokio::test]
async fn attribute_methods__test_write_attribute() {
    let cx = Cx::new(FIXTURES).await;
    // `topic.write_attribute :title, ..`, `topic[:title] = ..`, with a symbol and a string name.
    let topic = AtTopic::new().title("Still another topic");
    check("L415", &topic.attribute(AtTopic::title));
    let topic = topic.title("Still another topic: part 2");
    check("L418", &topic.attribute(AtTopic::title));
    let topic = topic.title("Still another topic: part 3");
    check("L421", &topic.attribute(AtTopic::title));
    let topic = topic.title("Still another topic: part 4");
    check("L424", &topic.attribute(AtTopic::title));
    drop(cx);
}

#[tokio::test]
async fn attribute_methods__test_write_attribute_can_write_aliased_attributes_as_well() {
    let cx = Cx::new(FIXTURES).await;
    // `Topic.new(title: "Don't change the topic")`, then `write_attribute :heading, "New topic"`
    // (the setter of the aliased column is `title`).
    let topic = AtTopic::new()
        .title("Don't change the topic")
        .title("New topic");
    check("L431", &topic.attribute(AtTopic::title));
    drop(cx);
}

#[tokio::test]
async fn attribute_methods__test_write_attribute_allows_writing_to_aliased_attributes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = AtTopic::query()
        .order_by(AtTopic::id.asc())
        .first(&tx)
        .await
        .unwrap()
        .expect("a topic");
    // `topic.update_columns(heading: "Hello!")` writes the aliased column straight away and
    // returns `true` (the block value Rails recorded): one row is written.
    let written = AtTopic::filter(AtTopic::id.eq(topic.id))
        .change()
        .title("Hello!")
        .update_all(&tx)
        .await
        .unwrap();
    check("L448", &(written == 1));
    // `topic.update(heading: "Hello!")` on the same (now updated) object: the stored title is
    // the new one and the update goes through.
    let current = AtTopic::find(topic.id, &tx).await.unwrap();
    let updated = current.change().title("Hello!").update(&tx).await.unwrap();
    check("L449", &(updated.title.as_deref() == Some("Hello!")));
}

#[tokio::test]
async fn attribute_methods__test_read_attribute() {
    let cx = Cx::new(FIXTURES).await;
    // `topic.read_attribute("title")`, `topic["title"]`, `read_attribute(:title)`, `topic[:title]`.
    let topic = AtTopic::new().title("Don't change the topic");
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
    let topic = AtTopic::new().title("Don't change the topic");
    check("L465", &topic.attribute(AtTopic::heading));
    check("L466", &topic.attribute(AtTopic::heading));
    check("L468", &topic.attribute(AtTopic::heading));
    check("L469", &topic.attribute(AtTopic::heading));
    drop(cx);
}

#[tokio::test]
async fn attribute_methods__test_write_nil_to_time_attribute() {
    let cx = Cx::new(FIXTURES).await;
    // `record.written_on = nil` on a time zone aware topic (zones are always UTC here, SPEC 12.20).
    let record = AtTopic::new().written_on(None::<NaiveDateTime>);
    check("L781", &record.attribute(AtTopic::written_on));
    drop(cx);
}

#[tokio::test]
async fn attribute_methods__test_global_methods_are_overwritten() {
    let cx = Cx::new(FIXTURES).await;
    // `computer.system` of a new `computers` record is its (unset) column, not `Kernel#system`:
    // the column reads as a value only after it is set.
    let unset = Computer::new();
    check("L1097", &unset.attribute(Computer::system).is_some());
    check("L1099", &unset.attribute(Computer::system));
    drop(cx);
}

#[tokio::test]
async fn attribute_methods__test_attribute_names_on_a_new_record() {
    let cx = Cx::new(FIXTURES).await;
    // `@target.column_names` is the model's columns, in table order.
    let names: Vec<&str> = AtTopic::COLUMNS.iter().map(|c| c.name).collect();
    check("L1343", &names);
    drop(cx);
}

#[tokio::test]
async fn attribute_methods__test_attribute_names_on_a_queried_record() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `@target.last!`: the attributes the row holds, in table order.
    let row = AtTopic::query()
        .order_by(AtTopic::id.desc())
        .first(&tx)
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
async fn attribute_methods__test_aliases_to_the_same_attribute_name_do_not_conflict_with_each_other(
) {
    let cx = Cx::new(FIXTURES).await;
    // `ToBeLoadedFirst.new(author_name: "author 1")`: `subject` is `author_name`.
    let first = ToBeLoadedFirst::new().author_name("author 1");
    check("L1419", &first.attribute(ToBeLoadedFirst::subject));
    check("L1420", &first.attribute_change(ToBeLoadedFirst::subject));
    // `ToBeLoadedSecond.new(title: "foo")`: `subject` is `title`.
    let second = ToBeLoadedSecond::new().title("foo");
    check("L1422", &second.attribute(ToBeLoadedSecond::subject));
    check("L1423", &second.attribute_change(ToBeLoadedSecond::subject));
    drop(cx);
}

/// `ActiveModel::Type::Boolean::FALSE_VALUES` as the text a string attribute casts each to
/// (`false`, `0`, `:"0"`, `"f"`, `:f`, `"F"`, `:F`, `"false"`, `:false`, `"FALSE"`, `:FALSE`,
/// `"off"`, `:off`, `"OFF"`, `:OFF`).
const FALSE_VALUES: [&str; 16] = [
    "false", "0", "0", "0", "f", "f", "F", "F", "false", "false", "FALSE", "FALSE", "off", "off",
    "OFF", "OFF",
];

fn written_on() -> NaiveDateTime {
    chrono::NaiveDate::from_ymd_opt(2024, 5, 6)
        .and_then(|d| d.and_hms_opt(7, 8, 9))
        .expect("moment")
}

#[tokio::test]
async fn attribute_methods__test_attribute_present() {
    let cx = Cx::new(FIXTURES).await;
    let t = AtTopic::new()
        .title("hello there!")
        .written_on(written_on())
        .author_name("");
    check("L164", &t.present(AtTopic::title));
    check("L165", &t.present(AtTopic::heading));
    check("L166", &t.present(AtTopic::written_on));
    check("L167", &t.present(AtTopic::content));
    check("L168", &t.present(AtTopic::author_name));
    drop(cx);
}

#[tokio::test]
async fn attribute_methods__test_attribute_present_with_booleans() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check("L174", &Boolean::new().value(false).present(Boolean::value));
    check("L178", &Boolean::new().value(true).present(Boolean::value));
    check("L181", &Boolean::new().present(Boolean::value));
    let b4 = Boolean::new().value(false).create(&tx).await.unwrap();
    let found = Boolean::find(b4.id, &tx).await.unwrap();
    check("L186", &found.present(Boolean::value));
}

#[tokio::test]
async fn attribute_methods__test_string_attribute_predicate() {
    let cx = Cx::new(FIXTURES).await;
    check("L563", &AtTopic::new().predicate(AtTopic::author_name));
    check(
        "L563",
        &AtTopic::new()
            .author_name("")
            .predicate(AtTopic::author_name),
    );
    check(
        "L563",
        &AtTopic::new()
            .author_name(" ")
            .predicate(AtTopic::author_name),
    );
    check(
        "L566",
        &AtTopic::new()
            .author_name("Name")
            .predicate(AtTopic::author_name),
    );
    for value in FALSE_VALUES {
        check(
            "L569",
            &AtTopic::new()
                .author_name(value)
                .predicate(AtTopic::author_name),
        );
    }
    drop(cx);
}

#[tokio::test]
async fn attribute_methods__test_number_attribute_predicate() {
    let cx = Cx::new(FIXTURES).await;
    // `nil`, `0` and `"0"` (a typed attribute takes the number the string casts to).
    check("L575", &Developer::new().predicate(Developer::salary));
    check(
        "L575",
        &Developer::new().salary(0).predicate(Developer::salary),
    );
    check(
        "L575",
        &Developer::new().salary(0).predicate(Developer::salary),
    );
    check(
        "L578",
        &Developer::new().salary(1).predicate(Developer::salary),
    );
    check(
        "L579",
        &Developer::new().salary(1).predicate(Developer::salary),
    );
    drop(cx);
}

#[tokio::test]
async fn attribute_methods__test_user_defined_text_attribute_predicate() {
    let cx = Cx::new(FIXTURES).await;
    check(
        "L600",
        &UserDefined::new()
            .user_defined_text("text")
            .predicate(UserDefined::user_defined_text),
    );
    for value in FALSE_VALUES {
        check(
            "L604",
            &UserDefined::new()
                .user_defined_text(value)
                .predicate(UserDefined::user_defined_text),
        );
    }
    drop(cx);
}

#[tokio::test]
async fn attribute_methods__test_user_defined_date_attribute_predicate() {
    let cx = Cx::new(FIXTURES).await;
    let topic = UserDefined::new().user_defined_date(written_on().date());
    check("L616", &topic.predicate(UserDefined::user_defined_date));
    drop(cx);
}

#[tokio::test]
async fn attribute_methods__test_user_defined_datetime_attribute_predicate() {
    let cx = Cx::new(FIXTURES).await;
    let topic = UserDefined::new().user_defined_datetime(written_on());
    check("L627", &topic.predicate(UserDefined::user_defined_datetime));
    drop(cx);
}

#[tokio::test]
async fn attribute_methods__test_user_defined_time_attribute_predicate() {
    let cx = Cx::new(FIXTURES).await;
    let topic = UserDefined::new().user_defined_time(written_on().time());
    check("L638", &topic.predicate(UserDefined::user_defined_time));
    drop(cx);
}

#[tokio::test]
async fn attribute_methods__test_user_defined_json_attribute_predicate() {
    let cx = Cx::new(FIXTURES).await;
    let topic = UserDefined::new().user_defined_json(serde_json::json!({ "key": "value" }));
    check("L649", &topic.predicate(UserDefined::user_defined_json));
    let topic = UserDefined::new().user_defined_json(serde_json::json!({}));
    check("L652", &topic.predicate(UserDefined::user_defined_json));
    drop(cx);
}

#[tokio::test]
async fn attribute_methods__test_custom_field_attribute_predicate() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Company.find_by_sql(..).first`: the extra columns are typed values of the row.
    let (string_value, int_value) = raw::query::<(String, i32)>(
        "SELECT c2.type AS string_value, c2.rating AS int_value \
         FROM companies c1, companies c2 WHERE c1.firm_id = c2.id AND c1.id = 2",
    )
    .one(&tx)
    .await
    .unwrap();
    check("L663", &string_value);
    check("L664", &string_value.predicate());
    let blank = "  ".to_owned();
    check("L667", &blank.predicate());
    check("L669", &int_value);
    check("L670", &int_value.predicate());
    check("L673", &0_i32.predicate());
}

/// `Topic.all.merge!(select: "topics.*, <expr> as is_test").first` after `Topic.create`: the
/// computed column is a typed value of the row.
async fn is_test(tx: &Transaction<'_>, truth: bool) -> bool {
    AtTopic::new().title("Budget").create(tx).await.unwrap();
    let condition = if truth {
        sql::val(2).eq(sql::val(2))
    } else {
        sql::val(1).eq(sql::val(2))
    };
    let rows = AtTopic::query()
        .order_by(AtTopic::id.asc())
        .limit(1)
        .select((AtTopic::id, condition))
        .all(tx)
        .await
        .unwrap();
    rows[0].1.predicate()
}

#[tokio::test]
async fn attribute_methods__test_typecast_attribute_from_select_to_false() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check("L743", &is_test(&tx, false).await);
}

#[tokio::test]
async fn attribute_methods__test_typecast_attribute_from_select_to_true() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check("L749", &is_test(&tx, true).await);
}
