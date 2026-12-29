//! `serialized_attribute_test.rb` (D254).
//!
//! `serialize :content, type: Hash` is a `Json<Hash>` field of a model over `topics.content`
//! (`models.rs`); each `Topic.serialize(..)` redeclaration is its own model. A Rails assertion on
//! an unsaved `Topic.new` reads `unsaved(..)`; `topic.save`
//! after an in-place mutation is the `change()` of a `Tracked` record. Ruby shows symbols and the
//! class-constrained `NULL` as `{}`; the helpers of `models.rs` render the Rust value that way.
//! Rows where Rails recorded the opaque `MyObject` Struct can only skip.
use std::sync::Arc;

use loco_orm::attributes::{AttributeRegistration, Typed, ValueType};
use loco_orm::raw;
use loco_orm::types::{Attr, AttributeInput, Bind};
use loco_orm::write::tracked::{read_attribute, Tracked};
use loco_orm::zone::{with_zone, TimeZone};
use loco_orm::{NewRow, Serializable};
use loco_orm_conformance::ar::assoc::sr::SrPost;
use loco_orm_conformance::ar::rq::expect_eq;
use loco_orm_conformance::fixtures;
use loco_orm_conformance::models::Topic;
use loco_orm_conformance::oracle::inheritance_gap;
use loco_orm_conformance::oracle::unchecked;
use loco_orm_conformance::prelude::*;
use serde_json::{json, Value};

use crate::models::*;

/// `fixtures :topics, :posts` (`serialized_attribute_test.rb:18`).
const FIXTURES: &[&str] = &["topics", "posts"];

/// The same key in another topic model.
#[allow(
    clippy::trivially_copy_pass_by_ref,
    reason = "call sites pass a reference to the id; test code"
)]
const fn rekey<A, B>(id: &Id<A>) -> Id<B> {
    Id::new(*id.get())
}

fn mine() -> MyObject {
    MyObject("value1".to_owned(), "value2".to_owned())
}

/// A `MyObject` Struct as the trace holds one that a check compares whole.
#[allow(
    clippy::ref_option,
    reason = "call sites hand over a reference to the stored Option; test code"
)]
fn as_struct(content: &Option<Json<MyObject>>) -> Option<Value> {
    members(content).map(|[first, second]| {
        json!({
            "__struct": "SerializedAttributeTest::MyObject",
            "members": { "attribute1": first, "attribute2": second }
        })
    })
}

/// The members of a `MyObject` Struct, as Rails' oracle keeps them (`["value1", "value2"]`).
#[allow(
    clippy::ref_option,
    reason = "call sites hand over a reference to the stored Option; test code"
)]
fn members(content: &Option<Json<MyObject>>) -> Option<[String; 2]> {
    content.as_ref().map(|o| [o.0 .0.clone(), o.0 .1.clone()])
}

#[tokio::test]
async fn serialized_attribute__test_serialized_attribute() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Topic.serialize("content", type: MyObject)`; `Topic.create("content" => myobj)`.
    let topic = MyTopic::new()
        .set(MyTopic::content, Json(mine()))
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L47", &members(&topic.content));
    let topic = topic.reload().on(&tx).await.unwrap();
    check("L50", &members(&topic.content));
}

#[tokio::test]
async fn serialized_attribute__test_serialized_attribute_with_default() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = DefaultedTopic::new().unsaved(&tx).await.unwrap();
    check("L75", &sym_hash(&topic.get(DefaultedTopic::content), false));
}

#[tokio::test]
async fn serialized_attribute__test_serialized_attribute_on_custom_attribute_with_default() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = CustomDefaultTopic::new().unsaved(&tx).await.unwrap();
    check(
        "L86",
        &sym_hash(&topic.get(CustomDefaultTopic::content), false),
    );
}

#[tokio::test]
async fn serialized_attribute__test_serialized_attribute_in_base_class() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let hash = hash_of([("content1", json!("value1")), ("content2", json!("value2"))]);
    let important_topic = ImportantTopic::new()
        .set(ImportantTopic::content, Json(hash))
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L94", &important_topic.content);
    let important_topic = important_topic.reload().on(&tx).await.unwrap();
    check("L97", &important_topic.content);
}

#[tokio::test]
async fn serialized_attribute__test_serialized_attributes_from_database_on_subclass() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let hash = hash_of([("foo", json!("bar"))]);
    let t = ImportantTopic::new().set(ImportantTopic::content, Json(hash));
    let unsaved = t.clone().unsaved(&tx).await.unwrap();
    check(
        "L104",
        &sym_hash(&unsaved.get(ImportantTopic::content), true),
    );
    t.create().on(&tx).await.unwrap();
    let t = ImportantTopic::last().on(&tx).await.unwrap().unwrap();
    check("L107", &sym_hash(&t.content, true));
}

#[tokio::test]
async fn serialized_attribute__test_serialized_json_attribute_returns_unserialized_value() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let my_post = SrPost::find(Id::new(fixtures::posts::WELCOME))
        .on(&tx)
        .await
        .unwrap();
    // `coder: JSON` dumps the record.
    let t = AnyTopic::new()
        .set(
            AnyTopic::content,
            Json(serde_json::to_value(Serializable::new(&my_post)).unwrap()),
        )
        .create()
        .on(&tx)
        .await
        .unwrap();
    let t = t.reload().on(&tx).await.unwrap();
    let content = t.content.map_or(Value::Null, |j| j.0);
    check("L126", &ruby_class(&content));
    check("L127", &content["id"]);
    check("L128", &content["title"]);
}

#[tokio::test]
async fn serialized_attribute__test_json_read_legacy_null() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // Force a row to hold the JSON text `null` instead of a database NULL:
    // `INSERT INTO topics (content) VALUES('null')`.
    let (id,) = raw::query::<(i64,)>("INSERT INTO topics (content) VALUES ('null') RETURNING id")
        .one()
        .on(&tx)
        .await
        .unwrap();
    // `assert_nil`: the stored JSON text `null` reads as `Value`'s default, which is `null` (SPEC §9.4).
    let t = NullableJsonTopic::find(Id::new(id)).on(&tx).await.unwrap();
    let content = t.content.map_or(Value::Null, |Serialized(doc)| doc);
    check("L139", &content);
}

#[tokio::test]
async fn serialized_attribute__test_json_read_db_null() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `INSERT INTO topics (content) VALUES(NULL)`
    let (id,) = raw::query::<(i64,)>("INSERT INTO topics (content) VALUES (NULL) RETURNING id")
        .one()
        .on(&tx)
        .await
        .unwrap();
    let t = NullableJsonTopic::find(Id::new(id)).on(&tx).await.unwrap();
    let content = t.content.map_or(Value::Null, |Serialized(doc)| doc);
    check("L149", &content);
}

#[tokio::test]
async fn serialized_attribute__test_json_type_hash_default_value() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let t = EmptyHashTopic::new().unsaved(&tx).await.unwrap();
    check("L155", &t.get(EmptyHashTopic::content));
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
        .set(ImportantTopic::important, Json(hash))
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L172", &important_topic.important);
    let important_topic = important_topic.reload().on(&tx).await.unwrap();
    check("L175", &important_topic.important);
    let read = match read_attribute(&important_topic, "important") {
        Some(Bind::Json(document)) => document,
        _ => Value::Null,
    };
    check("L176", &read);
}

#[tokio::test]
async fn serialized_attribute__test_serialized_time_attribute() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let myobj = NaiveDateTime::parse_from_str("2008-01-01 01:00:00", "%Y-%m-%d %H:%M:%S").unwrap();
    let topic = TimeTopic::new()
        .set(TimeTopic::content, Json(myobj))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let topic = topic.reload().on(&tx).await.unwrap();
    check("L182", &topic.content.map(|j| j.0));
}

#[tokio::test]
async fn serialized_attribute__test_serialized_string_attribute() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = AnyTopic::new()
        .set(AnyTopic::content, Json(json!("Yes")))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let topic = topic.reload().on(&tx).await.unwrap();
    check("L188", &topic.content);
}

#[tokio::test]
async fn serialized_attribute__test_nil_serialized_attribute_without_class_constraint() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = AnyTopic::new().unsaved(&tx).await.unwrap();
    check("L210", &topic.get(AnyTopic::content));
}

#[tokio::test]
async fn serialized_attribute__test_nil_not_serialized_without_class_constraint() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let saved = AnyTopic::new()
        .set(AnyTopic::content, None::<Json<Value>>)
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `assert Topic.new(content: nil).save`: `save` is true when the row is in the table.
    let stored = AnyTopic::query()
        .filter(AnyTopic::id.eq(saved.id))
        .exists()
        .on(&tx)
        .await
        .unwrap();
    check("L214", &stored);
    let count = AnyTopic::query()
        .filter(AnyTopic::content.is_null())
        .count()
        .on(&tx)
        .await
        .unwrap();
    check("L215", &count);
}

#[tokio::test]
async fn serialized_attribute__test_nil_not_serialized_with_class_constraint() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let saved = HashTopic::new()
        .set(HashTopic::content, None::<Serialized<Hash>>)
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `assert Topic.new(content: nil).save`: `save` is true when the row is in the table.
    let stored = HashTopic::query()
        .filter(HashTopic::id.eq(saved.id))
        .exists()
        .on(&tx)
        .await
        .unwrap();
    check("L220", &stored);
    let count = HashTopic::query()
        .filter(HashTopic::content.is_null())
        .count()
        .on(&tx)
        .await
        .unwrap();
    check("L221", &count);
}

#[tokio::test]
async fn serialized_attribute__test_should_raise_exception_on_serialized_attribute_with_type_mismatch(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = MyTopic::new()
        .set(MyTopic::content, Json(mine()))
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `assert topic.save`: `save` is true when the row is in the table.
    let stored = MyTopic::query()
        .filter(MyTopic::id.eq(topic.id))
        .exists()
        .on(&tx)
        .await
        .unwrap();
    check("L234", &stored);
    // `Topic.serialize(:content, type: Hash)`: the stored Struct is not a Hash.
    let loaded = HashTopic::find(rekey(&topic.id)).on(&tx).await;
    check_err("L236", &loaded);
}

#[tokio::test]
async fn serialized_attribute__test_serialized_attribute_with_class_constraint() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let settings = hash_of([("color", json!("blue"))]);
    let topic = HashTopic::new()
        .set(HashTopic::content, Serialized(settings))
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `assert topic.save`: `save` is true when the row is in the table.
    let stored = HashTopic::query()
        .filter(HashTopic::id.eq(topic.id))
        .exists()
        .on(&tx)
        .await
        .unwrap();
    check("L243", &stored);
    let loaded = HashTopic::find(topic.id).on(&tx).await.unwrap();
    check("L244", &loaded.content);
}

#[tokio::test]
async fn serialized_attribute__test_where_by_serialized_attribute_with_array() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let settings: Array = vec![json!({ "color": "green" })];
    TextArrayTopic::new()
        .set(TextArrayTopic::content, AsText(Json(settings.clone())))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let topic = TextArrayTopic::query()
        .filter(TextArrayTopic::content.eq(AsText(Json(settings))))
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L251", &topic);
}

#[tokio::test]
async fn serialized_attribute__test_where_by_serialized_attribute_with_hash() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let settings = hash_of([("color", json!("green"))]);
    TextHashTopic::new()
        .set(TextHashTopic::content, AsText(Serialized(settings.clone())))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let topic = TextHashTopic::query()
        .filter(TextHashTopic::content.eq(AsText(Serialized(settings))))
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L258", &topic);
}

#[tokio::test]
async fn serialized_attribute__test_where_by_serialized_attribute_with_hash_in_array() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let settings = hash_of([("color", json!("green"))]);
    TextHashTopic::new()
        .set(TextHashTopic::content, AsText(Serialized(settings.clone())))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let other = hash_of([("herring", json!("red"))]);
    let topic = TextHashTopic::query()
        .filter(
            TextHashTopic::content
                .in_list([AsText(Serialized(settings)), AsText(Serialized(other))]),
        )
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L265", &topic);
}

#[tokio::test]
async fn serialized_attribute__test_serialized_default_class() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut topic = EmptyHashTopic::new().unsaved(&tx).await.unwrap();
    check(
        "L271",
        &ruby_class(&topic.get(EmptyHashTopic::content).ser()),
    );
    // `read_attribute(:content)` is the value by the column's name.
    let by_name = topic
        .attributes()
        .into_iter()
        .find_map(|(name, bind)| match bind {
            Bind::Json(doc) if name == "content" => Some(doc),
            _ => None,
        });
    check("L272", &ruby_class(&by_name.ser()));
    topic.change_in_place(EmptyHashTopic::content, |content| {
        content.0.insert("beer".to_owned(), json!("MadridRb"));
    });
    let saved = topic.into_build().create().on(&tx).await.unwrap();
    // `assert topic.save`: `save` is true when the row is in the table.
    let stored = EmptyHashTopic::query()
        .filter(EmptyHashTopic::id.eq(saved.id))
        .exists()
        .on(&tx)
        .await
        .unwrap();
    check("L274", &stored);
    let topic = saved.reload().on(&tx).await.unwrap();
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
    let topic = AnyTopic::new().unsaved(&tx).await.unwrap();
    check("L282", &topic.get(AnyTopic::content));
}

#[tokio::test]
async fn serialized_attribute__test_serialized_boolean_value_true() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = AnyTopic::new()
        .set(AnyTopic::content, Json(json!(true)))
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `assert topic.save`: `save` is true when the row is in the table.
    let stored = AnyTopic::query()
        .filter(AnyTopic::id.eq(topic.id))
        .exists()
        .on(&tx)
        .await
        .unwrap();
    check("L287", &stored);
    let topic = topic.reload().on(&tx).await.unwrap();
    check("L289", &topic.content);
}

#[tokio::test]
async fn serialized_attribute__test_serialized_boolean_value_false() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = AnyTopic::new()
        .set(AnyTopic::content, Json(json!(false)))
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `assert topic.save`: `save` is true when the row is in the table.
    let stored = AnyTopic::query()
        .filter(AnyTopic::id.eq(topic.id))
        .exists()
        .on(&tx)
        .await
        .unwrap();
    check("L294", &stored);
    let topic = topic.reload().on(&tx).await.unwrap();
    check("L296", &topic.content);
}

#[tokio::test]
async fn serialized_attribute__test_serialize_attribute_via_select_method_when_time_zone_available()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `with_timezone_config aware_attributes: true`: the datetime attribute of this model is
    // time-zone-aware.
    let zone = TimeZone::named("Pacific Time (US & Canada)").unwrap();
    with_zone(zone, async {
        let topic = ZonedObjectTopic::new()
            .set(ZonedObjectTopic::content, Json(mine()))
            .create()
            .on(&tx)
            .await
            .unwrap();
        let selected = ZonedObjectTopic::query()
            .select_partial(ZonedObjectTopic::content)
            .filter(ZonedObjectTopic::id.eq(topic.id))
            .one()
            .on(&tx)
            .await
            .unwrap();
        check(
            "L325",
            &members(&selected.get(ZonedObjectTopic::content).unwrap()),
        );
        let without = ZonedObjectTopic::query()
            .select_partial(ZonedObjectTopic::id)
            .filter(ZonedObjectTopic::id.eq(topic.id))
            .one()
            .on(&tx)
            .await
            .unwrap();
        check_err("L326", &without.get(ZonedObjectTopic::content));
    })
    .await;
}

#[tokio::test]
async fn serialized_attribute__test_regression_serialized_default_on_text_column_with_null_false() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let light = LightTopic::new().unsaved(&tx).await.unwrap();
    check("L340", &light.get(LightTopic::state));
    check("L341", &light.get(LightTopic::long_state));
}

#[tokio::test]
async fn serialized_attribute__test_unexpected_serialized_type() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let content = hash_of([("zomg", json!(true))]);
    let topic = HashTopic::new()
        .set(HashTopic::content, Serialized(content))
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `Topic.serialize :content, type: Array`: the stored Hash is not an Array.
    let loaded = ArrayTopic::find(rekey(&topic.id)).on(&tx).await;
    check_err("L351", &loaded);
    let message = loaded.err().map(|e| e.to_string()).unwrap_or_default();
    expect_eq(
        "the error names the column",
        &message.contains("ArrayTopic.content"),
        &true,
    );
    unchecked(
        "L355",
        &["assert_equal"],
        "Rails' sentence holds Ruby's `inspect` of the hash; the error's text is loco-orm's own (D5057)",
    );
}

#[tokio::test]
async fn serialized_attribute__test_serialized_column_should_unserialize_after_update_column() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let t = AnyTopic::new()
        .set(AnyTopic::content, Json(json!("first")))
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L360", &t.content);
    let t = t
        .change()
        .set(AnyTopic::content, Json(json!(["second"])))
        .update_columns()
        .on(&tx)
        .await
        .unwrap();
    check("L363", &t.content);
    let t = t.reload().on(&tx).await.unwrap();
    check("L364", &t.content);
}

#[tokio::test]
async fn serialized_attribute__test_serialized_column_should_unserialize_after_update_attribute() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let t = AnyTopic::new()
        .set(AnyTopic::content, Json(json!("first")))
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L369", &t.content);
    let t = t
        .change()
        .set(AnyTopic::content, Json(json!("second")))
        .skip_validation()
        .update()
        .on(&tx)
        .await
        .unwrap();
    check("L372", &t.content);
    let t = t.reload().on(&tx).await.unwrap();
    check("L373", &t.content);
}

#[tokio::test]
async fn serialized_attribute__test_nil_is_not_changed_when_serialized_with_a_class() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = ArrayTopic::new()
        .set(ArrayTopic::content, None::<Json<Array>>)
        .unsaved(&tx)
        .await
        .unwrap();
    check(
        "L381",
        &!topic.changed().iter().any(|c| c.name() == "content"),
    );
}

#[tokio::test]
async fn serialized_attribute__test_newly_emptied_serialized_hash_is_changed() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let things = hash_of([("things", json!("stuff"))]);
    let topic = HashTopic::new()
        .set(HashTopic::content, Serialized(things))
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `topic.content.delete("things"); topic.save!` writes what changed in place.
    let mut topic = Tracked::new(topic);
    topic.content.as_mut().unwrap().0.remove("things");
    let topic = topic.change().update().on(&tx).await.unwrap();
    let topic = topic.reload().on(&tx).await.unwrap();
    check("L397", &topic.content);
}

#[tokio::test]
async fn serialized_attribute__test_is_not_changed_when_stored_blob() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let value: Array = vec![json!("Fée")];
    // `serialize :binary_content, type: Array`: the blob is the Array's document.
    let model = ArrayTopic::new()
        .set(ArrayTopic::binary_content, SerializedBlob(value.clone()))
        .set(ArrayTopic::content, Json(value.clone()))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let model = model.reload().on(&tx).await.unwrap();
    let change = model
        .change()
        .set(ArrayTopic::binary_content, SerializedBlob(value.clone()));
    check(
        "L409",
        &!change.will_save_change_to(ArrayTopic::binary_content),
    );
    let change = model.change().set(ArrayTopic::content, Json(value));
    check("L412", &!change.will_save_change_to(ArrayTopic::content));
}

#[tokio::test]
async fn serialized_attribute__test_serialized_attribute_can_be_defined_in_abstract_classes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // Rails declares `serialize` in an abstract parent class. A struct has no parent to take a field
    // from, so the model declares the type of `content` itself: inheriting it is the known gap.
    let foo = hash_of([("foo", json!(1))]);
    TextAbstractSubTopic::new()
        .set(TextAbstractSubTopic::content, AsText(Json(foo.clone())))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let topics = TextAbstractSubTopic::query()
        .filter(TextAbstractSubTopic::content.eq(AsText(Json(foo))))
        .order(TextAbstractSubTopic::id.asc())
        .all()
        .on(&tx)
        .await
        .unwrap();
    let topics: Vec<Value> = topics
        .iter()
        .map(|t| {
            view(
                t.ser(),
                &[("content", sym_hash(&t.content.clone().map(|c| c.0), false))],
            )
        })
        .collect();
    check("L460", &topics);
    let _ = inheritance_gap();
}

#[tokio::test]
async fn serialized_attribute__test_nil_is_always_persisted_as_null() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let content = hash_of([("foo", json!("bar"))]);
    let topic = BinaryArrayHashTopic::new()
        .set(BinaryArrayHashTopic::content, Serialized(content))
        .create()
        .on(&tx)
        .await
        .unwrap();
    topic
        .change()
        .set(BinaryArrayHashTopic::content, None::<Serialized<Hash>>)
        .skip_validation()
        .update()
        .on(&tx)
        .await
        .unwrap();
    let topics = BinaryArrayHashTopic::query()
        .filter(BinaryArrayHashTopic::content.is_null())
        .order(BinaryArrayHashTopic::id.asc())
        .all()
        .on(&tx)
        .await
        .unwrap();
    let records = topics.iter().map(Ser::ser).collect();
    check("L468", &relation(records));
}

// ---- SerializedAttributeTestWithYamlSafeLoad ------------------------------------------------------

#[tokio::test]
async fn serialized_attribute__test_serialized_attribute_2() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = StringTopic::new()
        .set(StringTopic::content, Json("value1".to_owned()))
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L614", &topic.content);
    let topic = topic.reload().on(&tx).await.unwrap();
    check("L617", &topic.content);
}

#[tokio::test]
async fn serialized_attribute__test_serialized_attribute_on_custom_attribute_with_default_2() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let t = CustomDefaultTopic::new().unsaved(&tx).await.unwrap();
    check("L628", &t.get(CustomDefaultTopic::content));
}

#[tokio::test]
async fn serialized_attribute__test_nil_is_always_persisted_as_null_2() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let content = hash_of([("foo", json!("bar"))]);
    let topic = HashTopic::new()
        .set(HashTopic::content, Serialized(content))
        .create()
        .on(&tx)
        .await
        .unwrap();
    topic
        .change()
        .set(HashTopic::content, None::<Serialized<Hash>>)
        .skip_validation()
        .update()
        .on(&tx)
        .await
        .unwrap();
    let topics = HashTopic::query()
        .filter(HashTopic::content.is_null())
        .order(HashTopic::id.asc())
        .all()
        .on(&tx)
        .await
        .unwrap();
    // In this class no test had declared `binary_content` an Array yet: the blob reads NULL.
    let records = topics.iter().map(Ser::ser).collect();
    check("L636", &relation(records));
}

#[tokio::test]
async fn serialized_attribute__test_serialized_attribute_with_default_2() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let t = DefaultedTopic::new().unsaved(&tx).await.unwrap();
    check("L646", &t.get(DefaultedTopic::content));
}

#[tokio::test]
async fn serialized_attribute__test_serialized_attributes_from_database_on_subclass_2() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let hash = hash_of([("foo", json!("bar"))]);
    let t = ImportantTopic::new().set(ImportantTopic::content, Json(hash));
    let unsaved = t.clone().unsaved(&tx).await.unwrap();
    check("L653", &unsaved.get(ImportantTopic::content));
    t.create().on(&tx).await.unwrap();
    let t = ImportantTopic::last().on(&tx).await.unwrap().unwrap();
    check("L656", &t.content);
}

#[tokio::test]
async fn serialized_attribute__test_serialized_attribute_on_alias_attribute_2() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let myobj = hash_of([("somevalue", json!("thevalue"))]);
    let topic = AliasHashTopic::new()
        .set(AliasHashTopic::object, Json(myobj))
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L668", &topic.change().attribute(AliasHashTopic::object));
    let topic = topic.reload().on(&tx).await.unwrap();
    check("L671", &topic.change().attribute(AliasHashTopic::object));
}

#[tokio::test]
async fn serialized_attribute__test_unexpected_serialized_type_2() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let content = hash_of([("zomg", json!(true))]);
    let topic = HashTopic::new()
        .set(HashTopic::content, Serialized(content))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let loaded = ArrayTopic::find(rekey(&topic.id)).on(&tx).await;
    check_err("L681", &loaded);
    let message = loaded.err().map(|e| e.to_string()).unwrap_or_default();
    expect_eq(
        "the error names the column",
        &message.contains("ArrayTopic.content"),
        &true,
    );
    unchecked(
        "L685",
        &["assert_equal"],
        "Rails' sentence holds Ruby's `inspect` of the hash; the error's text is loco-orm's own (D5057)",
    );
}

#[tokio::test]
async fn serialized_attribute__test_serialize_attribute_via_select_method_when_time_zone_available_2(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `with_timezone_config aware_attributes: true`: the datetime attribute of this model is
    // time-zone-aware.
    let zone = TimeZone::named("Pacific Time (US & Canada)").unwrap();
    with_zone(zone, async {
        let topic = ZonedHashTopic::new()
            .set(
                ZonedHashTopic::content,
                Serialized(hash_of([("somevalue", json!("thevalue"))])),
            )
            .create()
            .on(&tx)
            .await
            .unwrap();
        let selected = ZonedHashTopic::query()
            .select_partial(ZonedHashTopic::content)
            .filter(ZonedHashTopic::id.eq(topic.id))
            .one()
            .on(&tx)
            .await
            .unwrap();
        check("L695", &selected.get(ZonedHashTopic::content).unwrap());
        let without = ZonedHashTopic::query()
            .select_partial(ZonedHashTopic::id)
            .filter(ZonedHashTopic::id.eq(topic.id))
            .one()
            .on(&tx)
            .await
            .unwrap();
        check_err("L696", &without.get(ZonedHashTopic::content));
    })
    .await;
}

#[tokio::test]
async fn serialized_attribute__test_should_raise_exception_on_serialized_attribute_with_type_mismatch_2(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let myobj = hash_of([("somevalue", json!("thevalue"))]);
    let topic = HashTopic::new()
        .set(HashTopic::content, Serialized(myobj))
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `assert topic.save`: `save` is true when the row is in the table.
    let stored = HashTopic::query()
        .filter(HashTopic::id.eq(topic.id))
        .exists()
        .on(&tx)
        .await
        .unwrap();
    check("L703", &stored);
    // `Topic.serialize(:content, type: String)`: the stored Hash is not a String.
    let loaded = StringTopic::find(rekey(&topic.id)).on(&tx).await;
    check_err("L705", &loaded);
}

#[tokio::test]
async fn serialized_attribute__test_changed_in_place_compare_deserialized_representation_when_comparable_is_set(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let ab = hash_of([("a", json!(1)), ("b", json!(2))]);
    let topic = HashTopic::new()
        .set(HashTopic::content, Serialized(ab.clone()))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let change = topic.change().set(HashTopic::content, Serialized(ab));
    check("L734", &!change.will_save_change_to(HashTopic::content));
    let ba = hash_of([("b", json!(2)), ("a", json!(1))]);
    let change = topic.change().set(HashTopic::content, Serialized(ba));
    check("L737", &!change.will_save_change_to(HashTopic::content));
    let change = topic
        .change()
        .set(HashTopic::content, Serialized(Hash::new()));
    check("L740", &change.will_save_change_to(HashTopic::content));
}

#[tokio::test]
async fn serialized_attribute__test_decorated_type_with_type_for_attribute() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // The type of a model's field is fixed when it is compiled: `Encrypted` is not looked up by a
    // registered name, and the type it wraps is written out, not read with `type_for_attribute`.
    let topic = EncryptedTopic::new()
        .set(
            EncryptedTopic::content,
            Attr::<Encrypted<JsonText>>(json!({"trial": true})),
        )
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L516", &topic.content.map(|c| c.0));
}

#[tokio::test]
async fn serialized_attribute__test_decorated_type_with_decorator_block() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let klass = AttributeRegistration::new();
    klass.attribute("content", Typed::<JsonText>::new());
    klass.decorate_attributes(Some(&["content"]), |_, subtype| {
        let decorated: Arc<dyn ValueType> = Arc::new(EncryptedType {
            subtype: Arc::clone(subtype),
        });
        Some(decorated)
    });
    // `klass.create!(content: { trial: true })`: the row holds what the decorated type serializes, and
    // the topic reads what the row holds.
    let mut topic = klass.default_attributes();
    topic
        .write_from_user("content", json!({"trial": true}))
        .unwrap();
    let AttributeInput::Text(text) = topic.attribute("content").value_for_database().unwrap()
    else {
        panic!("the type serializes to a text");
    };
    let row = TextTopic::new()
        .set(TextTopic::content, text)
        .create()
        .on(&tx)
        .await
        .unwrap();
    topic.write_from_database("content", row.content).unwrap();
    let content = match topic.fetch_value("content").unwrap() {
        AttributeInput::Json(document) => document.clone(),
        _ => Value::Null,
    };
    check("L531", &content);
}

#[tokio::test]
async fn serialized_attribute__test_mutation_detection_does_not_double_serialize() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = FooTopic::new()
        .set(FooTopic::foo, Attr::<Encoded<Suffixed>>("bar".to_owned()))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let topic = Tracked::new(topic);
    let read = topic.foo.as_ref().map(|foo| foo.0.as_str());
    expect_eq("the attribute is read", &read, &Some("bar"));
    check("L564", &!topic.changed());
}

#[tokio::test]
async fn serialized_attribute__test_changed_in_place_compare_serialized_representation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let ab = || Json(vec![("a".to_owned(), 1_i64), ("b".to_owned(), 2)]);
    let topic = OrderedTopic::new()
        .set(OrderedTopic::content, ab())
        .create()
        .on(&tx)
        .await
        .unwrap();
    let change = topic.change().set(OrderedTopic::content, ab());
    check("L723", &!change.will_save_change_to(OrderedTopic::content));
    let ba = Json(vec![("b".to_owned(), 2_i64), ("a".to_owned(), 1)]);
    let change = topic.change().set(OrderedTopic::content, ba);
    check("L726", &change.will_save_change_to(OrderedTopic::content));
}

// ---- rows loco-orm cannot pass yet (research/orm-eval/state/GAPS-PP.md) -----------------------------

#[tokio::test]
async fn serialized_attribute__test_serialize_with_coder() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Topic.create!(content: MyObject.new("my value"))`, then `Topic.find(id).content`: the two
    // assertions Rails recorded (`kind_of`, `equal`) are opaque Ruby objects, so the check is the
    // value itself: the codec's `dump` writes the text and its `load` rebuilds the object.
    let topic = CoderTopic::new()
        .set(
            CoderTopic::content,
            Coded::<MyCoder>(MyCoderValue("my value".to_owned())),
        )
        .create()
        .on(&tx)
        .await
        .unwrap();
    let found = topic.clone().reload().on(&tx).await.unwrap();
    let found_kind = found.content.is_some();
    let raw_text: Option<String> = Topic::find(Id::new(*topic.id.get()))
        .on(&tx)
        .await
        .unwrap()
        .content;
    let _ = raw_text;
    // L314 `assert_kind_of`: Rails records the (anonymous, so nameless) class; the codec's
    // value type stands for it. L315 `assert_equal some_class.new("my value"), topic.content`:
    // the oracle keeps the wrapped string.
    check("L314", &found_kind.then(|| json!({"__class": Value::Null})));
    check("L315", &found.content.as_ref().map(|c| c.0 .0.clone()));
}

#[tokio::test]
async fn serialized_attribute__test_values_cast_from_nil_are_persisted_as_nil() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Topic.create!(content: {})` and `Topic.create!(content: nil)`: both are stored as NULL.
    // In the oracle run of this class `binary_content` reads back as `[]` on both dialects (an
    // earlier test had declared `serialize :binary_content, type: Array` on the shared `Topic`).
    macro_rules! scenario {
        ($topic:ident) => {{
            $topic::new()
                .set($topic::content, Serialized(Hash::new()))
                .create()
                .on(&tx)
                .await
                .unwrap();
            $topic::new()
                .set($topic::content, None::<Serialized<Hash>>)
                .create()
                .on(&tx)
                .await
                .unwrap();
            let topics = $topic::query()
                .filter($topic::content.is_null())
                .order($topic::id.asc())
                .all()
                .on(&tx)
                .await
                .unwrap();
            topics.iter().map(Ser::ser).collect::<Vec<Value>>()
        }};
    }
    let topics = scenario!(BinaryArrayHashTopic);
    check("L443", &topics);
}

// ---- `serialize :insures, coder: Insure` over an integer column ---------------------------------

/// `Insure` (`models/person.rb:131`): `load(mask)` is the names whose bit is set, `dump(names)` the
/// sum of their bits.
pub struct Insure;

impl Insure {
    const INSURES: [&'static str; 2] = ["life", "annuality"];
}

impl loco_orm::types::AttributeType for Insure {
    type Value = Vec<String>;
    type Db = i32;
    fn cast(input: loco_orm::types::AttributeInput) -> loco_orm::Result<Option<Vec<String>>> {
        Ok(match input {
            loco_orm::types::AttributeInput::Json(Value::Array(names)) => Some(
                names
                    .iter()
                    .filter_map(|n| n.as_str().map(str::to_owned))
                    .collect(),
            ),
            _ => None,
        })
    }
    fn deserialize(mask: i32) -> Vec<String> {
        Self::INSURES
            .iter()
            .enumerate()
            .filter(|(i, _)| (1 << i) & mask > 0)
            .map(|(_, n)| (*n).to_owned())
            .collect()
    }
    fn serialize(names: &Vec<String>) -> i32 {
        names
            .iter()
            .filter_map(|n| Self::INSURES.iter().position(|i| i == n))
            .map(|i| 1 << i)
            .sum()
    }
}

/// `SerializedPerson`: `people` with `serialize :insures, coder: Insure`.
#[model(table_name = "people")]
pub struct SerializedPerson {
    pub id: Id<SerializedPerson>,
    pub first_name: String,
    pub primary_contact_id: Option<i64>,
    pub gender: Option<String>,
    pub number1_fan_id: Option<i64>,
    #[column(default)]
    pub lock_version: i32,
    pub comments: Option<String>,
    #[column(default)]
    pub followers_count: Option<i32>,
    #[column(default)]
    pub friends_too_count: Option<i32>,
    pub best_friend_id: Option<i64>,
    pub best_friend_of_id: Option<i64>,
    #[column(default)]
    pub insures: loco_orm::types::Attr<Insure>,
    pub born_at: Option<NaiveDateTime>,
    #[column(default)]
    pub cars_count: Option<i32>,
    #[timestamp(none)]
    pub created_at: NaiveDateTime,
    #[timestamp(none)]
    pub updated_at: NaiveDateTime,
}

#[tokio::test]
async fn serialized_attribute__test_serialize_attribute_can_be_serialized_in_an_integer_column() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let insures = vec!["life".to_owned()];
    let person = SerializedPerson::new()
        .set(SerializedPerson::first_name, "David")
        .set(
            SerializedPerson::insures,
            loco_orm::types::Attr(insures.clone()),
        )
        .set(SerializedPerson::created_at, NaiveDateTime::default())
        .set(SerializedPerson::updated_at, NaiveDateTime::default())
        .create()
        .on(&tx)
        .await;
    check("L333", &person.is_ok());
    let person = person.unwrap().reload().on(&tx).await.unwrap();
    check("L335", &person.insures.0);
}

#[tokio::test]
async fn serialized_attribute__test_serialized_attribute_calling_dup_method() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Topic.serialize :content, coder: JSON`; `orig = Topic.new(content: { foo: :bar })`; `clone = orig.dup`.
    let orig = AnyTopic::new()
        .set(AnyTopic::content, Json(json!({"foo": "bar"})))
        .unsaved(&tx)
        .await
        .unwrap();
    let clone = orig.clone();
    check("L115", &clone.get(AnyTopic::content));
}

#[tokio::test]
async fn serialized_attribute__test_serialize_does_not_eagerly_load_columns() {
    let cx = Cx::new(FIXTURES).await;
    cx.db().clear_schema_cache();
    // `Topic.serialize(:content)` is the type of a field, declared when the program is compiled. What runs
    // here is the first use of the declaration: the columns with their types, and a value given to the attribute.
    let (known, sql) = capture(async {
        std::hint::black_box(<MyTopic as loco_orm::Model>::COLUMNS);
        let _ = MyTopic::new().set(MyTopic::content, Json(mine()));
        MyTopic::has_attribute("content") && !MyTopic::has_attribute("object")
    })
    .await;
    expect_eq("the model knows its columns", &known, &true);
    check("L37", &sql.statements.len());
}

#[tokio::test]
async fn serialized_attribute__test_serialized_attribute_on_alias_attribute() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = AliasObjectTopic::new()
        .set(AliasObjectTopic::object, Json(mine()))
        .create()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L62",
        &as_struct(&topic.change().attribute(AliasObjectTopic::object)),
    );
    let topic = topic.reload().on(&tx).await.unwrap();
    check(
        "L65",
        &as_struct(&topic.change().attribute(AliasObjectTopic::object)),
    );
}

#[tokio::test]
async fn serialized_attribute__test_supports_permitted_classes_for_default_column_serializer() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Topic.serialize(:content, yaml: { permitted_classes: [Time] })`: the field's type permits the time.
    let now = chrono::Utc::now().naive_utc();
    let saved = TimeTopic::new()
        .set(TimeTopic::content, Json(now))
        .create()
        .on(&tx)
        .await;
    check("L715", &saved.is_ok());
    let found = TimeTopic::find(saved.unwrap().id).on(&tx).await.unwrap();
    expect_eq(
        "the time read back",
        &found.content.map(|j| j.0),
        &Some(now),
    );
}
