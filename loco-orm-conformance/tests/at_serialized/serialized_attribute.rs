//! `serialized_attribute_test.rb` (D254).
//!
//! `serialize :content, type: Hash` is a `Json<Hash>` field of a model over `topics.content`
//! (`models.rs`); each `Topic.serialize(..)` redeclaration is its own model. A Rails assertion on
//! an unsaved `Topic.new` reads the row `create` returns (a builder has no readers); `topic.save`
//! after an in-place mutation is `change().content(..).update(..)`. Ruby shows symbols and the
//! class-constrained `NULL` as `{}`; the helpers of `models.rs` render the Rust value that way.
//! Rows where Rails recorded the opaque `MyObject` Struct can only skip.
use loco_orm_conformance::fixtures;
use loco_orm_conformance::models::Post;
use loco_orm_conformance::oracle::{known_gap, Dialect};
use loco_orm_conformance::prelude::*;
use serde_json::{json, Value};

use crate::models::*;

/// `fixtures :topics, :posts` (`serialized_attribute_test.rb:18`).
const FIXTURES: &[&str] = &["topics", "posts"];

fn gap(slug: &str) -> bool {
    known_gap(Dialect::Sqlite, slug) || known_gap(Dialect::Postgres, slug)
}

/// The same key in another topic model.
fn rekey<A, B>(id: &Id<A>) -> Id<B> {
    Id::new(*id.get())
}

fn mine() -> MyObject {
    MyObject("value1".to_owned(), "value2".to_owned())
}

/// A topic as Ruby holds it when `Topic.where(..)` finds it: `content` read through its
/// declaration, `binary_content` an Array document (an earlier test declared it).
fn found<T: Ser>(topic: &T, content: Value, binary: &Option<Vec<u8>>) -> Value {
    view(
        topic.ser(),
        &[
            ("content", content),
            ("binary_content", binary_array(binary)),
        ],
    )
}

#[tokio::test]
async fn serialized_attribute__test_serialized_attribute() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = MyTopic::new()
        .content(Json(mine()))
        .create(&tx)
        .await
        .unwrap();
    // Rails recorded the Struct opaque: both checks skip.
    check("L47", &topic.content);
    let topic = topic.reload(&tx).await.unwrap();
    check("L50", &topic.content);
}

#[tokio::test]
async fn serialized_attribute__test_serialized_attribute_on_alias_attribute() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `alias_attribute :object, :content`: the field is named `object`, the column is `content`.
    let topic = AliasObjectTopic::new()
        .object(Json(mine()))
        .create(&tx)
        .await
        .unwrap();
    check("L62", &topic.object);
    let topic = topic.reload(&tx).await.unwrap();
    check("L65", &topic.object);
}

#[tokio::test]
async fn serialized_attribute__test_serialized_attribute_with_default() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = DefaultedTopic::new().create(&tx).await.unwrap();
    check("L75", &sym_hash(&topic.content, false));
}

#[tokio::test]
async fn serialized_attribute__test_serialized_attribute_on_custom_attribute_with_default() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = CustomDefaultTopic::new().create(&tx).await.unwrap();
    check("L86", &sym_hash(&topic.content, false));
}

#[tokio::test]
async fn serialized_attribute__test_serialized_attribute_in_base_class() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let hash = hash_of([("content1", json!("value1")), ("content2", json!("value2"))]);
    let important_topic = ImportantTopic::new()
        .content(Json(hash))
        .create(&tx)
        .await
        .unwrap();
    check("L94", &important_topic.content);
    let important_topic = important_topic.reload(&tx).await.unwrap();
    check("L97", &important_topic.content);
}

#[tokio::test]
async fn serialized_attribute__test_serialized_attributes_from_database_on_subclass() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let hash = hash_of([("foo", json!("bar"))]);
    // `ImportantTopic.new(content: ..)` reads the unsaved record; the builder is read through
    // the row `create` returns.
    let t = ImportantTopic::new()
        .content(Json(hash))
        .create(&tx)
        .await
        .unwrap();
    check("L104", &sym_hash(&t.content, true));
    let t = ImportantTopic::last(&tx).await.unwrap().unwrap();
    check("L107", &sym_hash(&t.content, true));
}

#[tokio::test]
async fn serialized_attribute__test_serialized_json_attribute_returns_unserialized_value() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let my_post = Post::find(Id::new(fixtures::posts::WELCOME), &tx)
        .await
        .unwrap();
    // `coder: JSON` dumps the record's attributes.
    let doc = json!({
        "id": my_post.id.get(),
        "author_id": my_post.author_id,
        "title": my_post.title,
        "body": my_post.body,
    });
    let t = AnyTopic::new()
        .content(Json(doc))
        .create(&tx)
        .await
        .unwrap();
    let t = t.reload(&tx).await.unwrap();
    let content = t.content.map_or(Value::Null, |j| j.0);
    check("L126", &ruby_class(&content));
    check("L127", &content["id"]);
    check("L128", &content["title"]);
}

#[tokio::test]
async fn serialized_attribute__test_json_read_legacy_null() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // A row holding the JSON text `null` instead of a database NULL.
    let id = AnyTopic::new()
        .content(Json(Value::Null))
        .create(&tx)
        .await
        .unwrap()
        .id;
    let t = AnyTopic::find(id, &tx).await.unwrap();
    check("L139", &t.content.map(|j| j.0));
}

#[tokio::test]
async fn serialized_attribute__test_json_read_db_null() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let id = AnyTopic::new()
        .content(None::<Json<Value>>)
        .create(&tx)
        .await
        .unwrap()
        .id;
    let t = AnyTopic::find(id, &tx).await.unwrap();
    check("L149", &t.content);
}

#[tokio::test]
async fn serialized_attribute__test_json_type_hash_default_value() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let t = EmptyHashTopic::new().create(&tx).await.unwrap();
    check("L155", &t.content);
}

#[tokio::test]
async fn serialized_attribute__test_serialized_attribute_declared_in_subclass() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let hash = hash_of([
        ("important1", json!("value1")),
        ("important2", json!("value2")),
    ]);
    let important_topic = ImportantTopic::new()
        .important(Json(hash))
        .create(&tx)
        .await
        .unwrap();
    check("L172", &important_topic.important);
    let important_topic = important_topic.reload(&tx).await.unwrap();
    check("L175", &important_topic.important);
    check(
        "L176",
        &important_topic
            .clone()
            .change()
            .attribute(ImportantTopic::important),
    );
}

#[tokio::test]
async fn serialized_attribute__test_serialized_time_attribute() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let myobj = NaiveDateTime::parse_from_str("2008-01-01 01:00:00", "%Y-%m-%d %H:%M:%S").unwrap();
    let topic = TimeTopic::new()
        .content(Json(myobj))
        .create(&tx)
        .await
        .unwrap();
    let topic = topic.reload(&tx).await.unwrap();
    check("L182", &topic.content.map(|j| j.0));
}

#[tokio::test]
async fn serialized_attribute__test_serialized_string_attribute() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = AnyTopic::new()
        .content(Json(json!("Yes")))
        .create(&tx)
        .await
        .unwrap();
    let topic = topic.reload(&tx).await.unwrap();
    check("L188", &topic.content);
}

#[tokio::test]
async fn serialized_attribute__test_nil_serialized_attribute_without_class_constraint() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = AnyTopic::new().create(&tx).await.unwrap();
    check("L210", &topic.content);
}

#[tokio::test]
async fn serialized_attribute__test_nil_not_serialized_without_class_constraint() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let saved = AnyTopic::new()
        .content(None::<Json<Value>>)
        .create(&tx)
        .await;
    check("L214", &saved.is_ok());
    let count = AnyTopic::query()
        .filter(AnyTopic::content.is_null())
        .count(&tx)
        .await
        .unwrap();
    check("L215", &count);
}

#[tokio::test]
async fn serialized_attribute__test_nil_not_serialized_with_class_constraint() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let saved = HashTopic::new()
        .content(None::<Json<Hash>>)
        .create(&tx)
        .await;
    check("L220", &saved.is_ok());
    let count = HashTopic::query()
        .filter(HashTopic::content.is_null())
        .count(&tx)
        .await
        .unwrap();
    check("L221", &count);
}

#[tokio::test]
async fn serialized_attribute__test_should_raise_exception_on_serialized_attribute_with_type_mismatch(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = MyTopic::new().content(Json(mine())).create(&tx).await;
    check("L234", &topic.is_ok());
    let topic = topic.unwrap();
    // `Topic.serialize(:content, type: Hash)`: the stored Struct is not a Hash.
    let loaded = HashTopic::find(rekey(&topic.id), &tx).await;
    eprintln!("TMPLABEL {:?}", loaded.as_ref().err().map(|e| e.label()));
    check_err("L236", &loaded);
}

#[tokio::test]
async fn serialized_attribute__test_serialized_attribute_with_class_constraint() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let settings = hash_of([("color", json!("blue"))]);
    let topic = HashTopic::new().content(Json(settings)).create(&tx).await;
    check("L243", &topic.is_ok());
    let topic = topic.unwrap();
    let loaded = HashTopic::find(topic.id, &tx).await.unwrap();
    check("L244", &loaded.content);
}

#[tokio::test]
async fn serialized_attribute__test_where_by_serialized_attribute_with_array() {
    // PostgreSQL: a `Json` value does not compare with the `text` column (GAPS-AT-serialized).
    if known_gap(Dialect::Postgres, "serialized-where-text") {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let settings: Array = vec![json!({ "color": "green" })];
    ArrayTopic::new()
        .content(Json(settings.clone()))
        .create(&tx)
        .await
        .unwrap();
    let topic = ArrayTopic::query()
        .filter(ArrayTopic::content.eq(Json(settings)))
        .first(&tx)
        .await
        .unwrap();
    check(
        "L251",
        &topic.map(|t| found(&t, array_or_empty(&t.content), &t.binary_content)),
    );
}

#[tokio::test]
async fn serialized_attribute__test_where_by_serialized_attribute_with_hash() {
    // PostgreSQL: a `Json` value does not compare with the `text` column (GAPS-AT-serialized).
    if known_gap(Dialect::Postgres, "serialized-where-text") {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let settings = hash_of([("color", json!("green"))]);
    HashTopic::new()
        .content(Json(settings.clone()))
        .create(&tx)
        .await
        .unwrap();
    let topic = HashTopic::query()
        .filter(HashTopic::content.eq(Json(settings)))
        .first(&tx)
        .await
        .unwrap();
    check(
        "L258",
        &topic.map(|t| found(&t, hash_or_empty(&t.content), &t.binary_content)),
    );
}

#[tokio::test]
async fn serialized_attribute__test_where_by_serialized_attribute_with_hash_in_array() {
    // PostgreSQL: a `Json` value does not compare with the `text` column (GAPS-AT-serialized).
    if known_gap(Dialect::Postgres, "serialized-where-text") {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let settings = hash_of([("color", json!("green"))]);
    HashTopic::new()
        .content(Json(settings.clone()))
        .create(&tx)
        .await
        .unwrap();
    let other = hash_of([("herring", json!("red"))]);
    let topic = HashTopic::query()
        .filter(HashTopic::content.in_list([Json(settings), Json(other)]))
        .first(&tx)
        .await
        .unwrap();
    check(
        "L265",
        &topic.map(|t| found(&t, hash_or_empty(&t.content), &t.binary_content)),
    );
}

#[tokio::test]
async fn serialized_attribute__test_serialized_default_class() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = EmptyHashTopic::new().create(&tx).await.unwrap();
    check("L271", &ruby_class(&topic.content.ser()));
    check(
        "L272",
        &ruby_class(
            &topic
                .clone()
                .change()
                .attribute(EmptyHashTopic::content)
                .ser(),
        ),
    );
    let mut content = topic.content.clone().map(|j| j.0).unwrap_or_default();
    content.insert("beer".to_owned(), json!("MadridRb"));
    let saved = topic.change().content(Json(content)).update(&tx).await;
    check("L274", &saved.is_ok());
    let topic = saved.unwrap().reload(&tx).await.unwrap();
    check("L276", &ruby_class(&topic.content.ser()));
    check(
        "L277",
        &topic.content.as_ref().and_then(|j| j.0.get("beer")),
    );
}

#[tokio::test]
async fn serialized_attribute__test_serialized_no_default_class_for_object() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = AnyTopic::new().create(&tx).await.unwrap();
    check("L282", &topic.content);
}

#[tokio::test]
async fn serialized_attribute__test_serialized_boolean_value_true() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = AnyTopic::new().content(Json(json!(true))).create(&tx).await;
    check("L287", &topic.is_ok());
    let topic = topic.unwrap().reload(&tx).await.unwrap();
    check("L289", &topic.content);
}

#[tokio::test]
async fn serialized_attribute__test_serialized_boolean_value_false() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = AnyTopic::new()
        .content(Json(json!(false)))
        .create(&tx)
        .await;
    check("L294", &topic.is_ok());
    let topic = topic.unwrap().reload(&tx).await.unwrap();
    check("L296", &topic.content);
}

#[tokio::test]
async fn serialized_attribute__test_serialize_attribute_via_select_method_when_time_zone_available()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = MyTopic::new()
        .content(Json(mine()))
        .create(&tx)
        .await
        .unwrap();
    let selected = MyTopic::query()
        .select(MyTopic::content)
        .filter(MyTopic::id.eq(topic.id))
        .one(&tx)
        .await
        .unwrap();
    // Rails recorded the Struct opaque: the check skips.
    check("L325", &selected);
    // L326 (`Topic.select(:id).find(id).content` raises MissingAttributeError) is not a runtime
    // case here: a projection of `id` has no `content` to read, so it does not compile.
}

#[tokio::test]
async fn serialized_attribute__test_regression_serialized_default_on_text_column_with_null_false() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let light = LightTopic::new().create(&tx).await.unwrap();
    check("L340", &light.state);
    check("L341", &light.long_state);
}

#[tokio::test]
async fn serialized_attribute__test_unexpected_serialized_type() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let content = hash_of([("zomg", json!(true))]);
    let topic = HashTopic::new()
        .content(Json(content))
        .create(&tx)
        .await
        .unwrap();
    // `Topic.serialize :content, type: Array`: the stored Hash is not an Array. The message text
    // (L355, Ruby's `inspect` of the hash) is Rails' own and is not compared.
    let loaded = ArrayTopic::find(rekey(&topic.id), &tx).await;
    eprintln!("TMPLABEL {:?}", loaded.as_ref().err().map(|e| e.label()));
    check_err("L351", &loaded);
}

#[tokio::test]
async fn serialized_attribute__test_serialized_column_should_unserialize_after_update_column() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let t = AnyTopic::new()
        .content(Json(json!("first")))
        .create(&tx)
        .await
        .unwrap();
    check("L360", &t.content);
    let t = t
        .change()
        .content(Json(json!(["second"])))
        .update(&tx)
        .await
        .unwrap();
    check("L363", &t.content);
    let t = t.reload(&tx).await.unwrap();
    check("L364", &t.content);
}

#[tokio::test]
async fn serialized_attribute__test_serialized_column_should_unserialize_after_update_attribute() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let t = AnyTopic::new()
        .content(Json(json!("first")))
        .create(&tx)
        .await
        .unwrap();
    check("L369", &t.content);
    let t = t
        .change()
        .content(Json(json!("second")))
        .update(&tx)
        .await
        .unwrap();
    check("L372", &t.content);
    let t = t.reload(&tx).await.unwrap();
    check("L373", &t.content);
}

#[tokio::test]
async fn serialized_attribute__test_nil_is_not_changed_when_serialized_with_a_class() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = ArrayTopic::new().create(&tx).await.unwrap();
    let change = topic.change().content(None::<Json<Array>>);
    check("L381", &!change.will_save_change_to(ArrayTopic::content));
}

#[tokio::test]
async fn serialized_attribute__test_newly_emptied_serialized_hash_is_changed() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let things = hash_of([("things", json!("stuff"))]);
    let topic = HashTopic::new()
        .content(Json(things))
        .create(&tx)
        .await
        .unwrap();
    let mut content = topic.content.clone().map(|j| j.0).unwrap_or_default();
    content.remove("things");
    let topic = topic
        .change()
        .content(Json(content))
        .update(&tx)
        .await
        .unwrap();
    let topic = topic.reload(&tx).await.unwrap();
    check("L397", &topic.content);
}

#[tokio::test]
async fn serialized_attribute__test_is_not_changed_when_stored_blob() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let value: Array = vec![json!("Fée")];
    // `serialize :binary_content, type: Array`: the blob is the Array's document.
    let blob = serde_json::to_vec(&value).unwrap();
    let model = ArrayTopic::new()
        .binary_content(blob.clone())
        .content(Json(value.clone()))
        .create(&tx)
        .await
        .unwrap();
    let model = model.reload(&tx).await.unwrap();
    let change = model.clone().change().binary_content(blob);
    check(
        "L409",
        &!change.will_save_change_to(ArrayTopic::binary_content),
    );
    let change = model.change().content(Json(value));
    check("L412", &!change.will_save_change_to(ArrayTopic::content));
}

#[tokio::test]
async fn serialized_attribute__test_serialized_attribute_can_be_defined_in_abstract_classes() {
    // PostgreSQL: a `Json` value does not compare with the `text` column (GAPS-AT-serialized).
    if known_gap(Dialect::Postgres, "serialized-where-text") {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let foo = hash_of([("foo", json!(1))]);
    AbstractSubTopic::new()
        .content(Json(foo.clone()))
        .create(&tx)
        .await
        .unwrap();
    let topics = AbstractSubTopic::query()
        .filter(AbstractSubTopic::content.eq(Json(foo)))
        .order_by(AbstractSubTopic::id.asc())
        .all(&tx)
        .await
        .unwrap();
    let topics: Vec<Value> = topics
        .iter()
        .map(|t| view(t.ser(), &[("content", sym_hash(&t.content, false))]))
        .collect();
    check("L460", &topics);
}

#[tokio::test]
async fn serialized_attribute__test_nil_is_always_persisted_as_null() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let content = hash_of([("foo", json!("bar"))]);
    let topic = HashTopic::new()
        .content(Json(content))
        .create(&tx)
        .await
        .unwrap();
    topic
        .change()
        .content(None::<Json<Hash>>)
        .update(&tx)
        .await
        .unwrap();
    let topics = HashTopic::query()
        .filter(HashTopic::content.is_null())
        .order_by(HashTopic::id.asc())
        .all(&tx)
        .await
        .unwrap();
    let records = topics
        .iter()
        .map(|t| found(t, hash_or_empty(&t.content), &t.binary_content))
        .collect();
    check("L468", &relation(records));
}

// ---- SerializedAttributeTestWithYamlSafeLoad ------------------------------------------------------

#[tokio::test]
async fn serialized_attribute__test_serialized_attribute_2() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = StringTopic::new()
        .content(Json("value1".to_owned()))
        .create(&tx)
        .await
        .unwrap();
    check("L614", &topic.content);
    let topic = topic.reload(&tx).await.unwrap();
    check("L617", &topic.content);
}

#[tokio::test]
async fn serialized_attribute__test_serialized_attribute_on_custom_attribute_with_default_2() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let t = CustomDefaultTopic::new().create(&tx).await.unwrap();
    check("L628", &t.content);
}

#[tokio::test]
async fn serialized_attribute__test_nil_is_always_persisted_as_null_2() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let content = hash_of([("foo", json!("bar"))]);
    let topic = HashTopic::new()
        .content(Json(content))
        .create(&tx)
        .await
        .unwrap();
    topic
        .change()
        .content(None::<Json<Hash>>)
        .update(&tx)
        .await
        .unwrap();
    let topics = HashTopic::query()
        .filter(HashTopic::content.is_null())
        .order_by(HashTopic::id.asc())
        .all(&tx)
        .await
        .unwrap();
    let records = topics
        .iter()
        // In this class no test had declared `binary_content` an Array yet: the blob reads NULL.
        .map(|t| view(t.ser(), &[("content", hash_or_empty(&t.content))]))
        .collect();
    check("L636", &relation(records));
}

#[tokio::test]
async fn serialized_attribute__test_serialized_attribute_with_default_2() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let t = DefaultedTopic::new().create(&tx).await.unwrap();
    check("L646", &t.content);
}

#[tokio::test]
async fn serialized_attribute__test_serialized_attributes_from_database_on_subclass_2() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let hash = hash_of([("foo", json!("bar"))]);
    let t = ImportantTopic::new()
        .content(Json(hash))
        .create(&tx)
        .await
        .unwrap();
    check("L653", &t.content);
    let t = ImportantTopic::last(&tx).await.unwrap().unwrap();
    check("L656", &t.content);
}

#[tokio::test]
async fn serialized_attribute__test_serialized_attribute_on_alias_attribute_2() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let myobj = hash_of([("somevalue", json!("thevalue"))]);
    let topic = AliasHashTopic::new()
        .object(Json(myobj))
        .create(&tx)
        .await
        .unwrap();
    check("L668", &topic.object);
    let topic = topic.reload(&tx).await.unwrap();
    check("L671", &topic.object);
}

#[tokio::test]
async fn serialized_attribute__test_unexpected_serialized_type_2() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let content = hash_of([("zomg", json!(true))]);
    let topic = HashTopic::new()
        .content(Json(content))
        .create(&tx)
        .await
        .unwrap();
    // The message text (L685, Ruby's `inspect` of the hash) is Rails' own and is not compared.
    let loaded = ArrayTopic::find(rekey(&topic.id), &tx).await;
    eprintln!("TMPLABEL {:?}", loaded.as_ref().err().map(|e| e.label()));
    check_err("L681", &loaded);
}

#[tokio::test]
async fn serialized_attribute__test_serialize_attribute_via_select_method_when_time_zone_available_2(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let myobj = hash_of([("somevalue", json!("thevalue"))]);
    let topic = HashTopic::new()
        .content(Json(myobj))
        .create(&tx)
        .await
        .unwrap();
    let selected = HashTopic::query()
        .select(HashTopic::content)
        .filter(HashTopic::id.eq(topic.id))
        .one(&tx)
        .await
        .unwrap();
    check("L695", &selected);
    // L696 (`Topic.select(:id).find(id).content` raises MissingAttributeError) does not compile:
    // a projection of `id` has no `content`.
}

#[tokio::test]
async fn serialized_attribute__test_should_raise_exception_on_serialized_attribute_with_type_mismatch_2(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let myobj = hash_of([("somevalue", json!("thevalue"))]);
    let topic = HashTopic::new().content(Json(myobj)).create(&tx).await;
    check("L703", &topic.is_ok());
    let topic = topic.unwrap();
    // `Topic.serialize(:content, type: String)`: the stored Hash is not a String.
    let loaded = StringTopic::find(rekey(&topic.id), &tx).await;
    eprintln!("TMPLABEL {:?}", loaded.as_ref().err().map(|e| e.label()));
    check_err("L705", &loaded);
}

#[tokio::test]
async fn serialized_attribute__test_changed_in_place_compare_deserialized_representation_when_comparable_is_set(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let ab = hash_of([("a", json!(1)), ("b", json!(2))]);
    let topic = HashTopic::new()
        .content(Json(ab.clone()))
        .create(&tx)
        .await
        .unwrap();
    let change = topic.clone().change().content(Json(ab));
    check("L734", &!change.will_save_change_to(HashTopic::content));
    let ba = hash_of([("b", json!(2)), ("a", json!(1))]);
    let change = topic.clone().change().content(Json(ba));
    check("L737", &!change.will_save_change_to(HashTopic::content));
    let change = topic.change().content(Json(Hash::new()));
    check("L740", &change.will_save_change_to(HashTopic::content));
}

// ---- rows loco-orm cannot pass yet (GAPS-AT-serialized.md) ----------------------------------------

#[tokio::test]
async fn serialized_attribute__test_serialize_with_coder() {
    if gap("custom-coder") {
        return;
    }
    unreachable!("known gap: custom-coder");
}

#[tokio::test]
async fn serialized_attribute__test_values_cast_from_nil_are_persisted_as_nil() {
    if gap("serialized-default-null") {
        return;
    }
    unreachable!("known gap: serialized-default-null");
}
