//! `attribute_assignment_test.rb`: attributes are assigned column by column through the builder.
use loco_orm::attributes::{AttributeRegistration, Typed, ValueType};
use loco_orm::types::{AttributeInput, StringAttr};
use loco_orm_conformance::oracle::{known_gap, unchecked, Dialect};
use loco_orm_conformance::prelude::*;
use serde_json::Value;

use super::am__attribute::json_of;

type Text = Typed<StringAttr<{ usize::MAX }>>;

/// `Model.new(name: .., description: ..)`, then `model.name` and `model.description`: the names are given at run time.
fn assigned(name: &str, description: &str) -> (Value, Value) {
    let class = AttributeRegistration::new();
    class
        .attribute("name", Text::new())
        .attribute("description", Text::new());
    let mut model = class.default_attributes();
    model
        .assign([("name", name), ("description", description)])
        .unwrap();
    let read = |name| json_of(model.fetch_value(name).unwrap());
    (read("name"), read("description"))
}

#[tokio::test]
async fn am__attribute_assignment__test_simple_assignment() {
    let _cx = Cx::active_model().await;
    let (name, description) = assigned("hello", "world");
    check("L67", &name);
    check("L68", &description);
}

#[tokio::test]
async fn am__attribute_assignment__test_simple_assignment_alias() {
    let _cx = Cx::active_model().await;
    // `attributes=` is `assign_attributes`: one form here.
    let (name, description) = assigned("hello", "world");
    check("L75", &name);
    check("L76", &description);
}

#[tokio::test]
async fn am__attribute_assignment__test_permitted_attributes_can_be_used_for_mass_assignment() {
    let _cx = Cx::active_model().await;
    // The set takes any names: what a request may assign is the caller's choice, so there is no `permit!`.
    let (name, description) = assigned("Guille", "desc");
    check("L136", &name);
    check("L137", &description);
}

#[tokio::test]
async fn am__attribute_assignment__test_regular_hash_should_still_be_used_for_mass_assignment() {
    let _cx = Cx::active_model().await;
    let (name, description) = assigned("Guille", "m");
    check("L143", &name);
    check("L144", &description);
}

#[tokio::test]
async fn am__attribute_assignment__test_passing_an_object_with_each_pair_but_without_each() {
    let _cx = Cx::active_model().await;
    let class = AttributeRegistration::new();
    class
        .attribute("name", Text::new())
        .attribute("description", Text::new());
    let mut model = class.default_attributes();
    // An iterator of pairs, which is not a map.
    model
        .assign([("name", "hello"), ("description", "world")].into_iter())
        .unwrap();
    check("L158", &json_of(model.fetch_value("name").unwrap()));
    check("L159", &json_of(model.fetch_value("description").unwrap()));
}

/// `def broken_attribute=(value) raise ErrorFromAttributeWriter end`: the type refuses every value.
#[derive(Debug)]
struct Broken;

impl ValueType for Broken {
    fn assert_valid_value(&self, _: &AttributeInput) -> Result<()> {
        Err(Error::Configuration("ErrorFromAttributeWriter".into()))
    }
}

#[tokio::test]
async fn am__attribute_assignment__test_does_not_swallow_errors_raised_in_an_attribute_writer() {
    let _cx = Cx::active_model().await;
    let class = AttributeRegistration::new();
    class.attribute("broken_attribute", Broken);
    let assigned = class.default_attributes().assign([("broken_attribute", 1)]);
    check_err("L110", &assigned);
}

/// `model.assign_attributes(hz: 1)` names an attribute the class does not have.
#[tokio::test]
async fn am__attribute_assignment__test_assign_non_existing_attribute() {
    let _cx = Cx::active_model().await;
    let class = AttributeRegistration::new();
    class
        .attribute("name", Text::new())
        .attribute("description", Text::new());
    let assigned = class.default_attributes().assign([("hz", 1)]);
    check_err("L81", &assigned);
    unchecked(
        "L85",
        &["assert_equal"],
        "an error does not hold the record: the caller still has the set it assigned to",
    );
    let Err(Error::UnknownAttribute { name, .. }) = assigned else {
        panic!("not an unknown attribute: {assigned:?}");
    };
    check("L86", &name);
}

/// `metadata=` is private in `class Model`.
mod private_writer {
    use super::*;

    #[model(primary_key = none)]
    pub struct Model {
        pub name: Option<String>,
        metadata: Option<String>,
    }
}

/// `model.assign_attributes(metadata: { a: 1 })`, from outside the class.
#[tokio::test]
async fn am__attribute_assignment__test_assign_private_attribute() {
    use private_writer::Model;
    if known_gap(Dialect::Sqlite, "private-field-constant")
        || known_gap(Dialect::Postgres, "private-field-constant")
    {
        return;
    }
    let _cx = Cx::active_model().await;
    let model = Model::new().set(Model::metadata, "a");
    check_err("L104", &Ok(model.attribute(Model::metadata)));
}

/// `model.assign_attributes(ProtectedParams.new({}))`: nothing to assign is not an error, whatever
/// holds the nothing.
#[tokio::test]
async fn am__attribute_assignment__test_assigning_no_attributes_should_not_raise_even_if_the_hash_is_un_permitted(
) {
    let _cx = Cx::active_model().await;
    let class = AttributeRegistration::new();
    class.attribute("name", Text::new());
    let mut model = class.default_attributes();
    let none: [(&str, &str); 0] = [];
    let assigned = model.assign(none);
    let changed = !matches!(model.fetch_value("name"), Ok(AttributeInput::Nil));
    check("L149", &assigned.map(|()| changed.then_some(true)));
}
