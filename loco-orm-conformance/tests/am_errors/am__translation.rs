//! `activemodel/test/cases/translation_test.rb`: 26 manifest rows.
//!
//! A catalog stands for `I18n.backend.store_translations "en", ..`; a key of `activemodel.attributes` is a
//! model and an attribute path. A column or its name (`:name`, `"name"`) asks the same thing.

use loco_orm::messages::Messages;
use loco_orm_conformance::oracle::Dialect as OracleDialect;
use loco_orm_conformance::prelude::*;
use serde_json::json;

#[model(primary_key = none)]
struct Person {
    name: Option<String>,
    gender: Option<String>,
}

#[model(primary_key = none, model_name = "Person::Gender")]
struct Gender {
    attribute: Option<String>,
}

/// `class Child < Person`.
#[model(primary_key = none)]
struct Child {
    name: Option<String>,
}

/// A catalog that knows `Child`'s ancestor.
fn family() -> Messages {
    Messages::new().inherits::<Child, Person>()
}

fn person_name() -> Messages {
    family().attribute_name(Person::name, "person name attribute")
}

#[tokio::test]
async fn am__translation__test_translated_model_attributes() {
    let _cx = Cx::active_model().await;
    check(
        "L18",
        &person_name().human_attribute::<Person>("name", None),
    );
}

#[tokio::test]
async fn am__translation__test_translated_model_attributes_with_default() {
    let _cx = Cx::active_model().await;
    let catalog = Messages::new().global_attribute_name("name", "name default attribute");
    check("L23", &catalog.human_attribute::<Person>("name", None));
}

#[tokio::test]
async fn am__translation__test_translated_model_attributes_using_default_option() {
    let _cx = Cx::active_model().await;
    let default = Some("name default attribute");
    check(
        "L27",
        &Messages::new().human_attribute::<Person>("name", default),
    );
}

#[tokio::test]
async fn am__translation__test_translated_model_attributes_using_default_option_as_symbol() {
    // `default: :key` is looked up as a translation. A default is a text here, not a key.
    let _cx = Cx::active_model().await;
    let _ = known_gap(OracleDialect::current(), "translation-default-key");
}

#[tokio::test]
async fn am__translation__test_translated_model_attributes_falling_back_to_default() {
    let _cx = Cx::active_model().await;
    check(
        "L36",
        &Messages::new().human_attribute::<Person>("name", None),
    );
}

#[tokio::test]
async fn am__translation__test_translated_model_attributes_using_default_option_as_symbol_and_falling_back_to_default(
) {
    // `default: :key` is looked up as a translation. A default is a text here, not a key.
    let _cx = Cx::active_model().await;
    let _ = known_gap(OracleDialect::current(), "translation-default-key");
}

#[tokio::test]
async fn am__translation__test_translated_model_attributes_with_symbols() {
    let _cx = Cx::active_model().await;
    check("L45", &person_name().human_attribute_name(Person::name));
}

#[tokio::test]
async fn am__translation__test_translated_model_attributes_with_ancestor() {
    let _cx = Cx::active_model().await;
    let catalog = family().attribute_name(Child::name, "child name attribute");
    check("L50", &catalog.human_attribute::<Child>("name", None));
}

#[tokio::test]
async fn am__translation__test_translated_model_attributes_with_ancestors_fallback() {
    let _cx = Cx::active_model().await;
    check("L55", &person_name().human_attribute::<Child>("name", None));
}

#[tokio::test]
async fn am__translation__test_translated_model_attributes_with_attribute_matching_namespaced_model_name(
) {
    let _cx = Cx::active_model().await;
    let catalog = Messages::new()
        .attribute_name(Person::gender, "person gender")
        .attribute_name(Gender::attribute, "person gender attribute");
    check("L64", &catalog.human_attribute::<Person>("gender", None));
    check("L65", &catalog.human_attribute::<Gender>("attribute", None));
}

#[tokio::test]
async fn am__translation__test_translated_deeply_nested_model_attributes() {
    let _cx = Cx::active_model().await;
    let catalog = Messages::new()
        .attribute_name_at::<Person>("contacts.addresses.street", "Deeply Nested Address Street");
    check(
        "L70",
        &catalog.human_attribute::<Person>("contacts.addresses.street", None),
    );
}

#[tokio::test]
async fn am__translation__test_translated_nested_model_attributes() {
    let _cx = Cx::active_model().await;
    let catalog =
        Messages::new().attribute_name_at::<Person>("addresses.street", "Person Address Street");
    check(
        "L75",
        &catalog.human_attribute::<Person>("addresses.street", None),
    );
}

#[tokio::test]
async fn am__translation__test_translated_nested_model_attributes_with_namespace_fallback() {
    let _cx = Cx::active_model().await;
    let catalog = Messages::new().global_attribute_name("addresses.street", "Cool Address Street");
    check(
        "L80",
        &catalog.human_attribute::<Person>("addresses.street", None),
    );
}

#[tokio::test]
async fn am__translation__test_translated_model_names() {
    let _cx = Cx::active_model().await;
    let catalog = Messages::new().model_name::<Person>("person model");
    check("L85", &catalog.human_model_name::<Person>());
}

#[tokio::test]
async fn am__translation__test_translated_model_when_missing_translation() {
    let _cx = Cx::active_model().await;
    check("L89", &Messages::new().human_model_name::<Person>());
}

#[tokio::test]
async fn am__translation__test_translated_model_with_namespace() {
    let _cx = Cx::active_model().await;
    let catalog = Messages::new().model_name::<Gender>("gender model");
    check("L94", &catalog.human_model_name::<Gender>());
}

#[tokio::test]
async fn am__translation__test_translated_subclass_model() {
    let _cx = Cx::active_model().await;
    let catalog = family().model_name::<Child>("child model");
    check("L99", &catalog.human_model_name::<Child>());
}

#[tokio::test]
async fn am__translation__test_translated_subclass_model_when_ancestor_translation() {
    let _cx = Cx::active_model().await;
    let catalog = family().model_name::<Person>("person model");
    check("L104", &catalog.human_model_name::<Child>());
}

#[tokio::test]
async fn am__translation__test_translated_attributes_when_nil() {
    let _cx = Cx::active_model().await;
    let catalog =
        Messages::new().attribute_name_at::<Person>("addresses.street", "Person Address Street");
    check(
        "L109",
        &catalog.human_attribute::<Person>("addresses.", None),
    );
}

#[tokio::test]
async fn am__translation__test_translated_deeply_nested_attributes_when_nil() {
    let _cx = Cx::active_model().await;
    let catalog = Messages::new()
        .attribute_name_at::<Person>("contacts.addresses.street", "Deeply Nested Address Street");
    check(
        "L114",
        &catalog.human_attribute::<Person>("addresses.contacts.", None),
    );
}

#[tokio::test]
async fn am__translation__test_translated_subclass_model_when_missing_translation() {
    let _cx = Cx::active_model().await;
    check("L118", &family().human_model_name::<Child>());
}

#[tokio::test]
async fn am__translation__test_translated_model_with_default_value_when_missing_translation() {
    let _cx = Cx::active_model().await;
    check(
        "L122",
        &Messages::new().human_model_name_or::<Person>("dude"),
    );
}

#[tokio::test]
async fn am__translation__test_translated_model_with_default_key_when_missing_both_translations() {
    // `default: :key` is looked up as a translation. A default is a text here, not a key.
    let _cx = Cx::active_model().await;
    let _ = known_gap(OracleDialect::current(), "translation-default-key");
}

#[tokio::test]
async fn am__translation__test_human_does_not_modify_options() {
    // The default is lent read-only, so the call cannot change it.
    let _cx = Cx::active_model().await;
    let default = String::from("person model");
    let _ = Messages::new().human_model_name_or::<Person>(&default);
    check("L132", &json!({ ":default": default }));
}

#[tokio::test]
async fn am__translation__test_human_attribute_name_does_not_modify_options() {
    // The default is lent read-only, so the call cannot change it.
    let _cx = Cx::active_model().await;
    let default = String::from("Cool gender");
    let _ = Messages::new().human_attribute::<Person>("gender", Some(&default));
    check("L138", &json!({ ":default": default }));
}

#[tokio::test]
async fn am__translation__test_raise_on_missing_translations() {
    let _cx = Cx::active_model().await;
    // `raise_on_missing_translations` is a class setting in Rails, a method of its own here.
    check_err(
        "L143",
        &Messages::new().try_human_attribute::<Person>("name"),
    );
}
