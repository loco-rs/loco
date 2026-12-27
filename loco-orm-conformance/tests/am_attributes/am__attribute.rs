//! `attribute_test.rb`: `loco_orm::attributes::Attribute`.
#![allow(clippy::redundant_clone, reason = "the copy is what the test is about")]
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use loco_orm::attributes::{Attribute, Typed, Value as AnyValue, ValueType};
use loco_orm::types::{AttributeInput, FloatAttr, IntegerAttr, StringAttr};
use loco_orm::{Error, Result};
use loco_orm_conformance::oracle::{check_held, check_pair_equal, check_passes};
use loco_orm_conformance::prelude::*;
use serde_json::{json, Value};

pub type Integer = Typed<IntegerAttr<i64>>;
pub type Float = Typed<FloatAttr>;
pub type Text = Typed<StringAttr<{ usize::MAX }>>;

/// A run-time value as the traces spell it.
pub fn json_of(value: &AttributeInput) -> Value {
    match value {
        AttributeInput::Nil => Value::Null,
        AttributeInput::Bool(v) => json!(v),
        AttributeInput::Int(v) => json!(v),
        AttributeInput::Float(v) => json!(v),
        AttributeInput::Text(v) => json!(v),
        AttributeInput::Json(v) => v.clone(),
        other => panic!("no such value in these tests: {other:?}"),
    }
}

/// `attribute.value`.
fn value(attribute: &Attribute) -> Value {
    json_of(attribute.value().unwrap())
}

/// `attribute.value << text`.
fn push(attribute: &mut Attribute, text: &str) {
    let AttributeInput::Text(value) = attribute.value_mut().unwrap() else {
        panic!("a string");
    };
    value.push_str(text);
}

/// The text of a value, `value + suffix`.
fn text_of(value: AttributeInput) -> String {
    let AttributeInput::Text(text) = value else {
        panic!("a string: {value:?}");
    };
    text
}

/// `InscribingType`.
#[derive(Debug)]
struct InscribingType;

impl ValueType for InscribingType {
    fn changed_in_place(&self, _: &AttributeInput, _: &AttributeInput) -> bool {
        false
    }
    fn cast(&self, input: AttributeInput) -> Result<AttributeInput> {
        Ok(format!("cast({})", text_of(input)).into())
    }
    fn serialize_value(&self, value: AttributeInput) -> Result<AttributeInput> {
        Ok(format!("serialize({})", text_of(value)).into())
    }
    fn deserialize(&self, raw: AttributeInput) -> Result<AttributeInput> {
        Ok(format!("deserialize({})", text_of(raw)).into())
    }
}

/// `InscribingType` with `serialize_cast_value`.
#[derive(Debug)]
struct SerializesCastValue;

impl ValueType for SerializesCastValue {
    fn cast(&self, input: AttributeInput) -> Result<AttributeInput> {
        InscribingType.cast(input)
    }
    fn serialize_value(&self, value: AttributeInput) -> Result<AttributeInput> {
        InscribingType.serialize_value(value)
    }
    fn serialize_cast_value(&self, value: AttributeInput) -> Result<AttributeInput> {
        Ok(format!("serialize_cast_value({})", text_of(value)).into())
    }
}

/// `InscribingType` whose `deserialize` counts its calls and returns `answer`, or its argument.
#[derive(Debug, Default)]
struct CountsReads {
    count: Arc<AtomicUsize>,
    answer: Option<AttributeInput>,
}

impl ValueType for CountsReads {
    fn deserialize(&self, raw: AttributeInput) -> Result<AttributeInput> {
        self.count.fetch_add(1, Ordering::SeqCst);
        Ok(self.answer.clone().unwrap_or(raw))
    }
    fn changed_in_place(&self, _: &AttributeInput, _: &AttributeInput) -> bool {
        false
    }
}

/// `InscribingType` whose `serialize` counts its calls and returns nil.
#[derive(Debug, Default)]
struct CountsWrites {
    count: Arc<AtomicUsize>,
    changes_in_place: bool,
}

impl ValueType for CountsWrites {
    fn serialize_value(&self, _: AttributeInput) -> Result<AttributeInput> {
        self.count.fetch_add(1, Ordering::SeqCst);
        Ok(AttributeInput::Nil)
    }
    fn changed_in_place(&self, _: &AttributeInput, _: &AttributeInput) -> bool {
        self.changes_in_place
    }
}

/// An attribute as Rails recorded it: its class, name, value and the class of its type.
fn attribute_object(attribute: &Attribute) -> Value {
    let shown = format!("{attribute:?}");
    let word = |field: &str| -> String {
        let (_, rest) = shown.split_once(field).expect("a field");
        rest.chars()
            .take_while(|c| c.is_alphanumeric() || *c == ':' || *c == '_')
            .collect()
    };
    let class = word("type: ");
    let class = class.rsplit("::").next().unwrap_or_default();
    json!({
        "__object": format!("ActiveModel::Attribute::{}", word("kind: ")),
        "ivars": {
            "@name": { "__sym": attribute.name() },
            "@value_before_type_cast": json_of(attribute.value_before_type_cast()),
            "@type": { "__type": format!("ActiveModel::Type::{}", class.trim_end_matches("Attr")) },
            "@original_attribute": null,
        },
    })
}

/// `MyType`.
#[derive(Debug)]
struct MyType;

impl ValueType for MyType {
    fn cast(&self, input: AttributeInput) -> Result<AttributeInput> {
        Ok((text_of(input) + " from user").into())
    }
    fn deserialize(&self, raw: AttributeInput) -> Result<AttributeInput> {
        Ok((text_of(raw) + " from database").into())
    }
}

/// `type_which_raises_from_all_methods`.
#[derive(Debug)]
struct Raises;

impl ValueType for Raises {
    fn cast(&self, _: AttributeInput) -> Result<AttributeInput> {
        panic!("cast")
    }
    fn deserialize(&self, _: AttributeInput) -> Result<AttributeInput> {
        panic!("deserialize")
    }
    fn serialize_value(&self, _: AttributeInput) -> Result<AttributeInput> {
        panic!("serialize")
    }
    fn changed(&self, _: &AttributeInput, _: &AttributeInput, _: &AttributeInput) -> bool {
        panic!("changed")
    }
    fn changed_in_place(&self, _: &AttributeInput, _: &AttributeInput) -> bool {
        panic!("changed_in_place")
    }
}

/// The type whose `deserialize` makes a `Struct.new(:id)`.
#[derive(Debug)]
struct MakesStruct;

impl ValueType for MakesStruct {
    fn deserialize(&self, raw: AttributeInput) -> Result<AttributeInput> {
        Ok(json!({ "id": json_of(&raw) }).into())
    }
}

/// The type whose `assert_valid_value` refuses 1.
#[derive(Debug)]
struct RefusesOne;

impl ValueType for RefusesOne {
    fn assert_valid_value(&self, input: &AttributeInput) -> Result<()> {
        if *input == AttributeInput::Int(1) {
            return Err(Error::Configuration("ArgumentError".into()));
        }
        Ok(())
    }
}

#[tokio::test]
async fn am__attribute__test_from_database_read_type_casts_from_database() {
    let _cx = Cx::active_model().await;
    let attribute = Attribute::from_database("", "a value", Arc::new(InscribingType));
    check("L32", &value(&attribute));
}

#[tokio::test]
async fn am__attribute__test_from_user_read_type_casts_from_user() {
    let _cx = Cx::active_model().await;
    let attribute = Attribute::from_user("", "a value", Arc::new(InscribingType));
    check("L38", &value(&attribute));
}

#[tokio::test]
async fn am__attribute__test_reading_memoizes_the_value() {
    let _cx = Cx::active_model().await;
    let ty = CountsReads::default();
    let count = Arc::clone(&ty.count);
    let attribute = Attribute::from_database("", "whatever", Arc::new(ty));
    attribute.value().unwrap();
    attribute.value().unwrap();
    check("L52", &count.load(Ordering::SeqCst));
}

#[tokio::test]
async fn am__attribute__test_reading_memoizes_falsy_values() {
    let _cx = Cx::active_model().await;
    let ty = CountsReads {
        answer: Some(false.into()),
        ..CountsReads::default()
    };
    let count = Arc::clone(&ty.count);
    let attribute = Attribute::from_database("", "whatever", Arc::new(ty));
    attribute.value().unwrap();
    attribute.value().unwrap();
    check("L66", &count.load(Ordering::SeqCst));
}

#[tokio::test]
async fn am__attribute__test_value_before_type_cast_returns_the_given_value() {
    let _cx = Cx::active_model().await;
    let attribute = Attribute::from_database("", "raw value", Arc::new(InscribingType));
    check("L74", &json_of(attribute.value_before_type_cast()));
}

#[tokio::test]
async fn am__attribute__test_from_database_value_for_database_type_casts_to_and_from_database() {
    let _cx = Cx::active_model().await;
    let attribute = Attribute::from_database("", "whatever", Arc::new(InscribingType));
    check("L80", &json_of(&attribute.value_for_database().unwrap()));
}

#[tokio::test]
async fn am__attribute__test_from_user_value_for_database_type_casts_from_the_user_to_the_database()
{
    let _cx = Cx::active_model().await;
    let attribute = Attribute::from_user("", "whatever", Arc::new(InscribingType));
    check("L86", &json_of(&attribute.value_for_database().unwrap()));
}

#[tokio::test]
async fn am__attribute__test_from_user_value_for_database_uses_serialize_cast_value_when_possible()
{
    let _cx = Cx::active_model().await;
    let attribute = Attribute::from_user("", "whatever", Arc::new(SerializesCastValue));
    check("L100", &json_of(&attribute.value_for_database().unwrap()));
}

#[tokio::test]
async fn am__attribute__test_value_for_database_is_memoized() {
    let _cx = Cx::active_model().await;
    let ty = CountsWrites::default();
    let count = Arc::clone(&ty.count);
    let attribute = Attribute::from_user("", "whatever", Arc::new(ty));
    attribute.value_for_database().unwrap();
    attribute.value_for_database().unwrap();
    check("L114", &count.load(Ordering::SeqCst));
}

#[tokio::test]
async fn am__attribute__test_value_for_database_is_recomputed_when_value_changes_in_place() {
    let _cx = Cx::active_model().await;
    let ty = CountsWrites {
        changes_in_place: true,
        ..CountsWrites::default()
    };
    let count = Arc::clone(&ty.count);
    let attribute = Attribute::from_user("", "whatever", Arc::new(ty));
    attribute.value_for_database().unwrap();
    attribute.value_for_database().unwrap();
    check("L131", &count.load(Ordering::SeqCst));
}

#[tokio::test]
async fn am__attribute__test_duping_dups_the_value() {
    let _cx = Cx::active_model().await;
    let attribute = Attribute::from_database("", "a value", Arc::new(InscribingType));
    let read = attribute.value().unwrap();
    let dup = attribute.clone();
    let AttributeInput::Text(first) = read else {
        panic!("a string");
    };
    let AttributeInput::Text(second) = dup.value().unwrap() else {
        panic!("a string");
    };
    check_passes("L137", first == second && first.as_ptr() != second.as_ptr());
}

#[tokio::test]
async fn am__attribute__test_duping_does_not_dup_the_value_if_it_is_not_dupable() {
    let _cx = Cx::active_model().await;
    let ty = CountsReads::default();
    let count = Arc::clone(&ty.count);
    let attribute = Attribute::from_database("", false, Arc::new(ty));
    let read = attribute.value().unwrap().clone();
    let dup = attribute.clone();
    // `false` has no identity: the copy holds the value that was read, and does not cast again.
    let same = &read == dup.value().unwrap() && count.load(Ordering::SeqCst) == 1;
    check_passes("L144", same);
}

#[tokio::test]
async fn am__attribute__test_duping_does_not_eagerly_type_cast_if_we_have_not_yet_type_cast() {
    let _cx = Cx::active_model().await;
    let ty = CountsReads::default();
    let count = Arc::clone(&ty.count);
    let attribute = Attribute::from_database("", "my_attribute_value", Arc::new(ty));
    let _dup = attribute.clone();
    check("L157", &(count.load(Ordering::SeqCst) > 0));
}

#[tokio::test]
async fn am__attribute__test_with_value_from_user_returns_a_new_attribute_with_the_value_from_the_user(
) {
    let _cx = Cx::active_model().await;
    let old = Attribute::from_database("", "old", Arc::new(MyType));
    let new = old.with_value_from_user("new").unwrap();
    check("L177", &value(&old));
    check("L178", &value(&new));
}

#[tokio::test]
async fn am__attribute__test_with_value_from_database_returns_a_new_attribute_with_the_value_from_the_database(
) {
    let _cx = Cx::active_model().await;
    let old = Attribute::from_user("", "old", Arc::new(MyType));
    let new = old.with_value_from_database("new").unwrap();
    check("L185", &value(&old));
    check("L186", &value(&new));
}

#[tokio::test]
async fn am__attribute__test_uninitialized_attributes_yield_their_name_if_a_block_is_given_to_value(
) {
    let _cx = Cx::active_model().await;
    let block = |name: &str| AttributeInput::from(format!("{name}!"));
    let foo = Attribute::uninitialized("foo", Arc::new(AnyValue));
    let bar = Attribute::uninitialized("bar", Arc::new(AnyValue));
    check("L194", &json_of(&foo.value_or(block).unwrap()));
    check("L195", &json_of(&bar.value_or(block).unwrap()));
}

#[tokio::test]
async fn am__attribute__test_uninitialized_attributes_have_no_value() {
    let _cx = Cx::active_model().await;
    let foo = Attribute::uninitialized("foo", Arc::new(AnyValue));
    check("L199", &value(&foo));
}

#[tokio::test]
async fn am__attribute__test_attributes_equal_other_attributes_with_the_same_constructor_arguments()
{
    let _cx = Cx::active_model().await;
    let first = Attribute::from_database("foo", 1, Arc::new(Integer::new()));
    let second = Attribute::from_database("foo", 1, Arc::new(Integer::new()));
    check_pair_equal("L205", &first, &second);
}

#[tokio::test]
async fn am__attribute__test_attributes_do_not_equal_attributes_with_different_names() {
    let _cx = Cx::active_model().await;
    let first = Attribute::from_database("foo", 1, Arc::new(Integer::new()));
    let second = Attribute::from_database("bar", 1, Arc::new(Integer::new()));
    check(
        "L211",
        &(first != second).then(|| attribute_object(&second)),
    );
}

#[tokio::test]
async fn am__attribute__test_attributes_do_not_equal_attributes_with_different_types() {
    let _cx = Cx::active_model().await;
    let first = Attribute::from_database("foo", 1, Arc::new(Integer::new()));
    let second = Attribute::from_database("foo", 1, Arc::new(Float::new()));
    check(
        "L217",
        &(first != second).then(|| attribute_object(&second)),
    );
}

#[tokio::test]
async fn am__attribute__test_attributes_do_not_equal_attributes_with_different_values() {
    let _cx = Cx::active_model().await;
    let first = Attribute::from_database("foo", 1, Arc::new(Integer::new()));
    let second = Attribute::from_database("foo", 2, Arc::new(Integer::new()));
    check(
        "L223",
        &(first != second).then(|| attribute_object(&second)),
    );
}

#[tokio::test]
async fn am__attribute__test_attributes_do_not_equal_attributes_of_other_classes() {
    let _cx = Cx::active_model().await;
    let first = Attribute::from_database("foo", 1, Arc::new(Integer::new()));
    let second = Attribute::from_user("foo", 1, Arc::new(Integer::new()));
    check(
        "L229",
        &(first != second).then(|| attribute_object(&second)),
    );
}

#[tokio::test]
async fn am__attribute__test_an_attribute_has_not_been_read_by_default() {
    let _cx = Cx::active_model().await;
    let attribute = Attribute::from_database("foo", 1, Arc::new(AnyValue));
    check_passes("L234", !attribute.has_been_read());
}

#[tokio::test]
async fn am__attribute__test_an_attribute_has_been_read_when_its_value_is_calculated() {
    let _cx = Cx::active_model().await;
    let attribute = Attribute::from_database("foo", 1, Arc::new(AnyValue));
    attribute.value().unwrap();
    check_passes("L240", attribute.has_been_read());
}

#[tokio::test]
async fn am__attribute__test_an_attribute_is_not_changed_if_it_hasn_t_been_assigned_or_mutated() {
    let _cx = Cx::active_model().await;
    let attribute = Attribute::from_database("foo", 1, Arc::new(AnyValue));
    check_passes("L246", !attribute.changed().unwrap());
}

#[tokio::test]
async fn am__attribute__test_an_attribute_is_changed_if_it_s_been_assigned_a_new_value() {
    let _cx = Cx::active_model().await;
    let attribute = Attribute::from_database("foo", 1, Arc::new(AnyValue));
    let changed = attribute.with_value_from_user(2).unwrap();
    check_passes("L253", changed.changed().unwrap());
}

#[tokio::test]
async fn am__attribute__test_an_attribute_is_not_changed_if_it_s_assigned_the_same_value() {
    let _cx = Cx::active_model().await;
    let attribute = Attribute::from_database("foo", 1, Arc::new(AnyValue));
    let unchanged = attribute.with_value_from_user(1).unwrap();
    check_passes("L260", !unchanged.changed().unwrap());
}

#[tokio::test]
async fn am__attribute__test_an_attribute_cannot_be_mutated_if_it_has_not_been_read_and_skips_expensive_calculations(
) {
    let _cx = Cx::active_model().await;
    let attribute = Attribute::from_database("foo", "bar", Arc::new(Raises));
    check_passes("L268", !attribute.changed_in_place().unwrap());
}

#[tokio::test]
async fn am__attribute__test_an_attribute_is_changed_if_it_has_been_mutated() {
    let _cx = Cx::active_model().await;
    let mut attribute = Attribute::from_database("foo", "bar", Arc::new(Text::new()));
    push(&mut attribute, "!");
    check_passes("L275", attribute.changed_in_place().unwrap());
    check_passes("L276", attribute.changed().unwrap());
}

#[tokio::test]
async fn am__attribute__test_an_attribute_can_forget_its_changes() {
    let _cx = Cx::active_model().await;
    let attribute = Attribute::from_database("foo", "bar", Arc::new(Text::new()));
    let changed = attribute.with_value_from_user("foo").unwrap();
    let forgotten = changed.forgetting_assignment().unwrap();
    check_passes("L284", changed.changed().unwrap());
    check_passes("L285", !forgotten.changed().unwrap());
}

#[tokio::test]
async fn am__attribute__test_forgetting_assignment_on_an_unchanged_from_database_attribute_re_deserializes_its_value(
) {
    let _cx = Cx::active_model().await;
    let original = Attribute::from_database("foo", 123, Arc::new(MakesStruct));
    check("L301", &value(&original)["id"]);
    let forgotten = original.forgetting_assignment().unwrap();
    check("L304", &value(&forgotten)["id"]);
    let (before, after) = (original.value().unwrap(), forgotten.value().unwrap());
    check_passes("L306", !std::ptr::eq(before, after));
}

#[tokio::test]
async fn am__attribute__test_with_value_from_user_validates_the_value() {
    let _cx = Cx::active_model().await;
    let attribute = Attribute::from_database("foo", 1, Arc::new(RefusesOne));
    check("L318", &value(&attribute));
    check("L319", &value(&attribute.with_value_from_user(2).unwrap()));
    check_err("L320", &attribute.with_value_from_user(1));
}

#[tokio::test]
async fn am__attribute__test_with_type_preserves_mutations() {
    let _cx = Cx::active_model().await;
    let mut attribute = Attribute::from_database("foo", "", Arc::new(AnyValue));
    push(&mut attribute, "1");
    let typed = attribute.with_type(Arc::new(Integer::new())).unwrap();
    check("L329", &value(&typed));
}
