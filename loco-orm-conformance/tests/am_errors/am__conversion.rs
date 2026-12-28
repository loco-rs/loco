//! `activemodel/test/cases/conversion_test.rb`: 14 manifest rows.
//!
//! Ruby's `Contact` takes any `id`; here a model declares its key, so an array `id` is a model with two key
//! columns. `Contact.new(id: 1)`, "persisted" as it has an id, is a record. ActiveModel joins a composite key
//! with `-` unless told otherwise, loco-orm with `_` as ActiveRecord does; the models say which.

use crate::support::binds;
use loco_orm::naming::ModelName;
use loco_orm_conformance::prelude::*;

#[model(table_name = "contacts")]
struct Contact {
    id: Id<Contact>,
    name: Option<String>,
}

macro_rules! pair {
    ($name:ident, $delimiter:literal) => {
        /// `Contact` with two key columns.
        #[model(table_name = "contacts", primary_key = (a, b), param_delimiter = $delimiter)]
        struct $name {
            a: String,
            b: String,
        }

        impl $name {
            fn record() -> Self {
                Self {
                    a: "abc".into(),
                    b: "xyz".into(),
                }
            }
        }
    };
}
pair!(Hyphen, "-");
pair!(Underscore, "_");
pair!(Semicolon, ";");

#[model(primary_key = none)]
struct Helicopter {
    name: Option<String>,
}

#[model(primary_key = none, model_name = "Helicopter::Comanche")]
struct Comanche {
    name: Option<String>,
}

#[model(primary_key = none, model_name = apache_name)]
struct Apache {
    name: Option<String>,
}

fn apache_name() -> ModelName {
    ModelName {
        collection: "attack_helicopters".into(),
        element: "ah-64".into(),
        ..ModelName::new("Helicopter::Apache")
    }
}

/// `Contact.new(id: 1)`.
fn first() -> Contact {
    Contact {
        id: Id::new(1),
        name: None,
    }
}

/// `Contact.new`.
fn unsaved() -> loco_orm::write::Built<Contact> {
    Contact::query().build(Contact::new())
}

#[tokio::test]
async fn am__conversion__test_to_model_default_implementation_returns_self() {
    let _cx = Cx::active_model().await;
    let contact = first();
    let itself = std::ptr::eq(contact.to_model(), &raw const contact);
    // `Contact.new` holds no attribute, so the attributes are those of the unsaved record.
    let set: Vec<&str> = Contact::new()
        .changes()
        .iter()
        .map(|change| change.column().name())
        .collect();
    let attributes: serde_json::Map<String, serde_json::Value> = set
        .into_iter()
        .map(|name| (name.to_owned(), serde_json::Value::Null))
        .collect();
    let class = Contact::model_name().name;
    check(
        "L10",
        &itself.then(|| serde_json::json!({ "__model": class, "attributes": attributes })),
    );
}

#[tokio::test]
async fn am__conversion__test_to_key_default_implementation_returns_nil_for_new_records() {
    let _cx = Cx::active_model().await;
    check("L14", &unsaved().to_key().map(binds));
}

#[tokio::test]
async fn am__conversion__test_to_key_default_implementation_returns_the_id_in_an_array_for_persisted_records(
) {
    let _cx = Cx::active_model().await;
    check("L18", &binds(first().to_key()));
}

#[tokio::test]
async fn am__conversion__test_to_key_doesn_t_double_wrap_composite_id_s() {
    let _cx = Cx::active_model().await;
    check("L22", &binds(Hyphen::record().to_key()));
}

#[tokio::test]
async fn am__conversion__test_to_param_default_implementation_returns_nil_for_new_records() {
    let _cx = Cx::active_model().await;
    check("L26", &unsaved().to_param());
}

#[tokio::test]
async fn am__conversion__test_to_param_default_implementation_returns_a_string_of_ids_for_persisted_records(
) {
    let _cx = Cx::active_model().await;
    check("L30", &first().to_param());
}

#[tokio::test]
async fn am__conversion__test_to_param_returns_the_string_joined_by() {
    let _cx = Cx::active_model().await;
    check("L34", &Hyphen::record().to_param());
}

#[tokio::test]
async fn am__conversion__test_to_param_returns_nil_if_composite_id_is_incomplete() {
    let _cx = Cx::active_model().await;
    let built = Hyphen::query().build(Hyphen::new().set(Hyphen::a, "1"));
    check("L38", &built.to_param());
}

#[tokio::test]
async fn am__conversion__test_to_param_returns_nil_if_to_key_is_nil() {
    // Rails' subclass answers `persisted?` with true and has no key. No value here is both, so that
    // `persisted?` is ignored is not checked.
    let _cx = Cx::active_model().await;
    // A stored record always has its key here, so only one from `new` can lack it.
    let contact = unsaved();
    check_held(
        "L48",
        &["assert_nil"],
        contact.to_key().is_none() && contact.to_param().is_none(),
    );
    check("L48#0", &contact.to_param());
}

#[tokio::test]
async fn am__conversion__test_to_partial_path_default_implementation_returns_a_string_giving_a_relative_path(
) {
    let _cx = Cx::active_model().await;
    check("L52", &first().to_partial_path());
    check("L53", &Helicopter { name: None }.to_partial_path());
}

#[tokio::test]
async fn am__conversion__test_to_partial_path_handles_namespaced_models() {
    let _cx = Cx::active_model().await;
    check("L58", &Comanche { name: None }.to_partial_path());
}

#[tokio::test]
async fn am__conversion__test_to_partial_path_handles_non_standard_model_name() {
    let _cx = Cx::active_model().await;
    check("L62", &Apache { name: None }.to_partial_path());
}

#[tokio::test]
async fn am__conversion__test_to_param_delimiter_allows_redefining_the_delimiter_used_in_to_param()
{
    let _cx = Cx::active_model().await;
    // The delimiter is part of the model, not a setting changed at run time.
    check("L68", &Underscore::record().to_param());
}

#[tokio::test]
async fn am__conversion__test_to_param_delimiter_is_defined_per_class() {
    let _cx = Cx::active_model().await;
    check("L80", &Underscore::record().to_param());
    check("L81", &Semicolon::record().to_param());
}
