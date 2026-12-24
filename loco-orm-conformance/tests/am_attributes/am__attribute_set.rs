//! `attribute_set_test.rb`: `loco_orm::attributes::AttributeSet` and its `Builder`.
#![allow(clippy::disallowed_names, reason = "the names of the Rails test")]
use std::sync::Arc;

use loco_orm::attributes::{
    Attribute, AttributeSet, AttributeTypes, Builder, Value as AnyValue, ValueType,
};
use loco_orm::types::AttributeInput;
use loco_orm::Result;
use loco_orm_conformance::oracle::{check_held, check_pair_equal, check_passes};
use loco_orm_conformance::prelude::*;
use serde_json::{json, Value};

use super::am__attribute::{json_of, Float, Integer, Text};

/// `{ foo: foo, bar: bar }` of types.
fn foo_bar(foo: impl ValueType, bar: impl ValueType) -> Builder {
    Builder::new(AttributeTypes::new().with("foo", foo).with("bar", bar))
}

/// `{ foo: foo }` of types.
fn only_foo(foo: impl ValueType) -> Builder {
    Builder::new(AttributeTypes::new().with("foo", foo))
}

/// `builder.build_from_database(values)`.
fn build<V: Into<AttributeInput>, const N: usize>(
    builder: &Builder,
    values: [(&str, V); N],
) -> AttributeSet {
    builder.build_from_database(values, &AttributeTypes::new())
}

/// `builder.build_from_database`.
fn build_empty(builder: &Builder) -> AttributeSet {
    build::<i64, 0>(builder, [])
}

/// `attributes_with_uninitialized_key`.
fn attributes_with_uninitialized_key() -> AttributeSet {
    build(&foo_bar(Integer::new(), Float::new()), [("foo", "1.1")])
}

/// `attributes[name].value`.
fn value(attributes: &AttributeSet, name: &str) -> Value {
    json_of(attributes.attribute(name).value().unwrap())
}

/// `attributes.fetch_value(name)`.
fn fetch(attributes: &AttributeSet, name: &str) -> Value {
    json_of(attributes.fetch_value(name).unwrap())
}

/// A hash with symbol keys.
fn hash(entries: &[(String, AttributeInput)]) -> Value {
    entries
        .iter()
        .map(|(name, value)| (format!(":{name}"), json_of(value)))
        .collect::<serde_json::Map<_, _>>()
        .into()
}

/// Names as symbols.
fn syms(names: &[&str]) -> Vec<Sym> {
    names.iter().map(|name| Sym::new(name)).collect()
}

/// `value + suffix`; nil stays nil.
fn append(value: AttributeInput, suffix: &str) -> AttributeInput {
    match value {
        AttributeInput::Text(text) => (text + suffix).into(),
        other => other,
    }
}

/// `MyType`.
#[derive(Debug)]
struct MyType;

impl ValueType for MyType {
    fn cast(&self, input: AttributeInput) -> Result<AttributeInput> {
        Ok(append(input, " from user"))
    }
    fn deserialize(&self, raw: AttributeInput) -> Result<AttributeInput> {
        Ok(append(raw, " from database"))
    }
}

/// `MySerializedType`.
#[derive(Debug)]
struct MySerializedType;

impl ValueType for MySerializedType {
    fn serialize_value(&self, value: AttributeInput) -> Result<AttributeInput> {
        Ok(append(value, " serialized"))
    }
}

/// `CustomMutableType`.
#[derive(Debug)]
struct CustomMutableType;

impl ValueType for CustomMutableType {
    fn serialize_value(&self, value: AttributeInput) -> Result<AttributeInput> {
        Ok(match value {
            AttributeInput::Json(value) => value.to_string().into(),
            other => other,
        })
    }
    fn deserialize(&self, raw: AttributeInput) -> Result<AttributeInput> {
        Ok(match raw {
            AttributeInput::Text(text) => serde_json::from_str::<Value>(&text).unwrap().into(),
            other => other,
        })
    }
    fn changed_in_place(&self, raw: &AttributeInput, new: &AttributeInput) -> bool {
        self.deserialize(raw.clone()).unwrap() != *new
    }
}

#[tokio::test]
async fn am__attribute_set__test_building_a_new_set_from_raw_attributes() {
    let _cx = Cx::active_model().await;
    let builder = foo_bar(Integer::new(), Float::new());
    let attributes = build(&builder, [("foo", "1.1"), ("bar", "2.2")]);
    check("L13", &value(&attributes, "foo"));
    check("L14", &value(&attributes, "bar"));
    check("L15", &Sym::new(attributes.attribute("foo").name()));
    check("L16", &Sym::new(attributes.attribute("bar").name()));
}

#[tokio::test]
async fn am__attribute_set__test_building_with_custom_types() {
    let _cx = Cx::active_model().await;
    let builder = only_foo(Float::new());
    let additional = AttributeTypes::new().with("bar", Integer::new());
    let attributes = builder.build_from_database([("foo", "3.3"), ("bar", "4.4")], &additional);
    check("L23", &value(&attributes, "foo"));
    check("L24", &value(&attributes, "bar"));
}

#[tokio::test]
async fn am__attribute_set__test_returns_a_null_object() {
    let _cx = Cx::active_model().await;
    let attributes = build(&only_foo(Float::new()), [("foo", "3.3")]);
    let before = |name| json_of(attributes.attribute(name).value_before_type_cast());
    check("L31", &before("foo"));
    check("L32", &before("bar"));
    check("L33", &Sym::new(attributes.attribute("bar").name()));
}

#[tokio::test]
async fn am__attribute_set__test_deep_duping_creates_a_new_hash_and_dups_each_attribute() {
    let _cx = Cx::active_model().await;
    let builder = foo_bar(Integer::new(), Text::new());
    let attributes = build(
        &builder,
        [("foo", AttributeInput::Int(1)), ("bar", "foo".into())],
    );
    attributes.fetch_value("foo").unwrap();
    attributes.fetch_value("bar").unwrap();
    let mut duped = attributes.clone();
    duped.write_from_database("foo", 2).unwrap();
    let bar = duped.attribute_mut("bar").unwrap().value_mut().unwrap();
    *bar = append(bar.clone(), "bar");
    check("L66", &value(&attributes, "foo"));
    check("L67", &value(&duped, "foo"));
    check("L68", &value(&attributes, "bar"));
    check("L69", &value(&duped, "bar"));
}

#[tokio::test]
async fn am__attribute_set__test_to_hash_returns_a_hash_of_the_type_cast_values() {
    let _cx = Cx::active_model().await;
    let builder = foo_bar(Integer::new(), Float::new());
    let attributes = build(&builder, [("foo", "1.1"), ("bar", "2.2")]);
    check("L86", &hash(&attributes.to_hash().unwrap()));
    check("L87", &hash(&attributes.to_hash().unwrap()));
}

#[tokio::test]
async fn am__attribute_set__test_to_hash_maintains_order() {
    let _cx = Cx::active_model().await;
    let builder = foo_bar(Integer::new(), Float::new());
    let attributes = build(&builder, [("foo", "2.2"), ("bar", "3.3")]);
    attributes.fetch_value("bar").unwrap();
    let hash = attributes.to_hash().unwrap();
    let pairs: Vec<_> = hash
        .iter()
        .map(|(name, value)| (Sym::new(name), json_of(value)))
        .collect();
    check("L97", &pairs);
}

#[tokio::test]
async fn am__attribute_set__test_values_before_type_cast() {
    let _cx = Cx::active_model().await;
    let builder = foo_bar(Integer::new(), Integer::new());
    let attributes = build(&builder, [("foo", "1.1"), ("bar", "2.2")]);
    check("L104", &hash(&attributes.values_before_type_cast()));
}

#[tokio::test]
async fn am__attribute_set__test_known_columns_are_built_with_uninitialized_attributes() {
    let _cx = Cx::active_model().await;
    let attributes = attributes_with_uninitialized_key();
    check_passes("L109", attributes.attribute("foo").initialized());
    check_passes("L110", !attributes.attribute("bar").initialized());
}

#[tokio::test]
async fn am__attribute_set__test_uninitialized_attributes_are_not_included_in_the_attributes_hash()
{
    let _cx = Cx::active_model().await;
    let attributes = attributes_with_uninitialized_key();
    check("L115", &hash(&attributes.to_hash().unwrap()));
}

#[tokio::test]
async fn am__attribute_set__test_uninitialized_attributes_are_not_included_in_keys() {
    let _cx = Cx::active_model().await;
    let attributes = attributes_with_uninitialized_key();
    check("L120", &syms(&attributes.keys()));
}

#[tokio::test]
async fn am__attribute_set__test_uninitialized_attributes_return_false_for_key() {
    let _cx = Cx::active_model().await;
    let attributes = attributes_with_uninitialized_key();
    check("L125", &attributes.contains_key("foo"));
    check("L126", &attributes.contains_key("bar"));
}

#[tokio::test]
async fn am__attribute_set__test_unknown_attributes_return_false_for_key() {
    let _cx = Cx::active_model().await;
    let attributes = attributes_with_uninitialized_key();
    check("L131", &attributes.contains_key("wibble"));
}

#[tokio::test]
async fn am__attribute_set__test_fetch_value_returns_the_value_for_the_given_initialized_attribute()
{
    let _cx = Cx::active_model().await;
    let builder = foo_bar(Integer::new(), Float::new());
    let attributes = build(&builder, [("foo", "1.1"), ("bar", "2.2")]);
    check("L138", &fetch(&attributes, "foo"));
    check("L139", &fetch(&attributes, "bar"));
}

#[tokio::test]
async fn am__attribute_set__test_fetch_value_returns_nil_for_unknown_attributes() {
    let _cx = Cx::active_model().await;
    let attributes = attributes_with_uninitialized_key();
    let fetched = attributes.fetch_value_or("wibble", |_| "hello".into());
    check("L144", &json_of(&fetched.unwrap()));
}

#[tokio::test]
async fn am__attribute_set__test_fetch_value_returns_nil_for_unknown_attributes_when_types_has_a_default(
) {
    let _cx = Cx::active_model().await;
    // Every `AttributeTypes` answers `Type::Value` for a name it does not have.
    let attributes = build_empty(&Builder::new(AttributeTypes::new()));
    let fetched = attributes.fetch_value_or("wibble", |_| "hello".into());
    check("L152", &json_of(&fetched.unwrap()));
}

#[tokio::test]
async fn am__attribute_set__test_fetch_value_uses_the_given_block_for_uninitialized_attributes() {
    let _cx = Cx::active_model().await;
    let attributes = attributes_with_uninitialized_key();
    let fetched = attributes.fetch_value_or("bar", |name| format!("{name}!").into());
    check("L158", &json_of(&fetched.unwrap()));
}

#[tokio::test]
async fn am__attribute_set__test_fetch_value_returns_nil_for_uninitialized_attributes_if_no_block_is_given(
) {
    let _cx = Cx::active_model().await;
    let attributes = attributes_with_uninitialized_key();
    check("L163", &fetch(&attributes, "bar"));
}

#[tokio::test]
async fn am__attribute_set__test_the_primary_key_is_always_initialized() {
    let _cx = Cx::active_model().await;
    let mut defaults = AttributeSet::new();
    let nil = AttributeInput::Nil;
    defaults.insert(Attribute::from_user("foo", nil, Arc::new(AnyValue)));
    let builder = only_foo(Integer::new()).defaults(defaults);
    let attributes = build_empty(&builder);
    check("L171", &attributes.contains_key("foo"));
    check("L172", &syms(&attributes.keys()));
    check_passes("L173", attributes.attribute("foo").initialized());
}

#[tokio::test]
async fn am__attribute_set__test_write_from_database_sets_the_attribute_with_database_typecasting()
{
    let _cx = Cx::active_model().await;
    let mut attributes = build_empty(&only_foo(MyType));
    check("L195", &fetch(&attributes, "foo"));
    attributes.write_from_database("foo", "value").unwrap();
    check("L199", &fetch(&attributes, "foo"));
}

#[tokio::test]
async fn am__attribute_set__test_write_from_user_sets_the_attribute_with_user_typecasting() {
    let _cx = Cx::active_model().await;
    let mut attributes = build_empty(&only_foo(MyType));
    check("L206", &fetch(&attributes, "foo"));
    attributes.write_from_user("foo", "value").unwrap();
    check("L210", &fetch(&attributes, "foo"));
}

#[tokio::test]
async fn am__attribute_set__test_values_for_database() {
    let _cx = Cx::active_model().await;
    let mut attributes = build_empty(&only_foo(MySerializedType));
    attributes.write_from_user("foo", "value").unwrap();
    check("L225", &hash(&attributes.values_for_database().unwrap()));
}

#[tokio::test]
async fn am__attribute_set__test_freezing_doesn_t_prevent_the_set_from_materializing() {
    let _cx = Cx::active_model().await;
    let attributes = build(&only_foo(Text::new()), [("foo", "1")]);
    // A shared reference is what cannot be written through; the values are cast through it.
    let frozen: &AttributeSet = &attributes;
    check("L233", &hash(&frozen.to_hash().unwrap()));
}

#[tokio::test]
async fn am__attribute_set__test_accessed_attributes_returns_only_attributes_which_have_been_read()
{
    let _cx = Cx::active_model().await;
    let attributes = build(&foo_bar(AnyValue, AnyValue), [("foo", "1"), ("bar", "2")]);
    check("L255", &syms(&attributes.accessed()));
    attributes.fetch_value("foo").unwrap();
    check("L259", &syms(&attributes.accessed()));
}

#[tokio::test]
async fn am__attribute_set__test_map_returns_a_new_attribute_set_with_the_changes_applied() {
    let _cx = Cx::active_model().await;
    let builder = foo_bar(Integer::new(), Integer::new());
    let attributes = build(&builder, [("foo", "1"), ("bar", "2")]);
    let new_attributes = attributes
        .map(|attribute| {
            let AttributeInput::Int(n) = attribute.value()? else {
                panic!("an integer");
            };
            attribute.with_cast_value(n + 1)
        })
        .unwrap();
    check("L269", &fetch(&new_attributes, "foo"));
    check("L270", &fetch(&new_attributes, "bar"));
}

#[tokio::test]
async fn am__attribute_set__test_comparison_for_equality_is_correctly_implemented() {
    let _cx = Cx::active_model().await;
    let builder = foo_bar(Integer::new(), Integer::new());
    let attributes = build(&builder, [("foo", "1"), ("bar", "2")]);
    let attributes2 = build(&builder, [("foo", "1"), ("bar", "2")]);
    let attributes3 = build(&builder, [("foo", "2"), ("bar", "2")]);
    let attributes4 = attributes.clone();
    check_pair_equal("L280", &attributes, &attributes2);
    check_held("L281", &["refute_equal"], attributes2 != attributes3);
    check_pair_equal("L282", &attributes, &attributes4);
    check_pair_equal("L283", &attributes4, &attributes);
}

#[tokio::test]
async fn am__attribute_set__test_custom_type_is_mutable() {
    let _cx = Cx::active_model().await;
    let attribute_set = build(&only_foo(CustomMutableType), [("foo", "[]")]);
    attribute_set.fetch_value("foo").unwrap();
    let mut dup = attribute_set.clone();
    let foo = dup.attribute_mut("foo").unwrap().value_mut().unwrap();
    let AttributeInput::Json(Value::Array(items)) = foo else {
        panic!("an array");
    };
    items.push(json!("2"));
    let differs = value(&attribute_set, "foo") != value(&dup, "foo");
    assert!(differs);
    check("L319", &value(&dup, "foo"));
}
