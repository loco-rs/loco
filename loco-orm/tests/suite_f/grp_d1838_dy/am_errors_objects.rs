//! Rails' `ActiveModel::Error` objects, `Name`, `Conversion` and `Access`: expected values are those
//! `activemodel/test/cases` asserts (the ports are in loco-orm-conformance, `am_errors`).
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::error::{ErrorFilter, ErrorKind, ValidationError, ValidationErrors};
use loco_orm::messages::Messages;
use loco_orm::naming::ModelName;
use loco_orm::prelude::*;
use serde_json::{json, Value};

#[model(table_name = "am_people", model_name = "Blog::Person")]
pub struct Person {
    pub id: Id<Person>,
    pub name: String,
    pub age: i64,
}

fn sample() -> ValidationErrors {
    let mut errors = ValidationErrors::new();
    errors.add_kind(Person::name, ErrorKind::Blank);
    errors.push(ValidationError::new(
        Person::age,
        ErrorKind::TooLong { count: 5 },
    ));
    errors.push(
        ValidationError::new(Person::name, ErrorKind::Named("odd_name")).with_message("is odd"),
    );
    errors
}

#[test]
fn an_error_has_attribute_kind_options_and_message() {
    let error = ValidationError::new(Person::name, ErrorKind::TooLong { count: 5 });
    assert_eq!(error.attribute(), "name");
    assert_eq!(error.kind().code(), "too_long");
    assert_eq!(Value::Object(error.options()), json!({ "count": 5 }));
    assert_eq!(error.message(), "is too long (maximum is 5 characters)");
    assert_eq!(
        error.full_message(),
        "Name is too long (maximum is 5 characters)"
    );
    assert_eq!(
        error,
        ValidationError::new(Person::name, ErrorKind::TooLong { count: 5 })
    );
    assert_ne!(
        error,
        ValidationError::new(Person::age, ErrorKind::TooLong { count: 5 })
    );
}

#[test]
fn filters_find_and_delete() {
    let mut errors = sample();
    assert_eq!(errors.matching(&ErrorFilter::on(Person::name)).len(), 2);
    assert_eq!(
        errors
            .matching(&ErrorFilter::on(Person::name).code("blank"))
            .len(),
        1
    );
    assert_eq!(
        errors
            .matching(&ErrorFilter::on(Person::age).option("count", 4))
            .len(),
        0
    );
    assert!(errors.include(Person::age));
    assert_eq!(
        errors.delete_matching(&ErrorFilter::on(Person::age).option("count", 5)),
        ["is too long (maximum is 5 characters)"]
    );
    assert!(!errors.include(Person::age));
    assert_eq!(errors.first().unwrap().message(), "can't be blank");
    errors.clear();
    assert!(errors.is_empty() && errors.first().is_none());
}

#[test]
fn errors_as_json_and_by_attribute() {
    let errors = sample();
    assert_eq!(
        Value::Object(errors.to_json()),
        json!({ "name": ["can't be blank", "is odd"], "age": ["is too long (maximum is 5 characters)"] })
    );
    assert_eq!(
        Value::Object(errors.details_json()),
        json!({
            "name": [{ "error": "blank" }, { "error": "odd_name" }],
            "age": [{ "error": "too_long", "count": 5 }]
        })
    );
    let groups = errors.group_by_attribute();
    let sizes: Vec<_> = groups
        .iter()
        .map(|(name, all)| (name.as_str(), all.len()))
        .collect();
    assert_eq!(sizes, [("name", 2), ("age", 1)]);
}

#[test]
fn a_catalog_names_an_attribute_or_reports_it_missing() {
    let catalog = Messages::new().attribute_name(Person::name, "Full name");
    assert_eq!(
        catalog.try_human_attribute::<Person>("name").unwrap(),
        "Full name"
    );
    let missing = catalog.try_human_attribute::<Person>("age");
    assert!(
        matches!(missing, Err(Error::MissingTranslation { .. })),
        "{missing:?}"
    );
}

#[test]
fn model_names() {
    let name = ModelName::new("Post::TrackBack");
    assert_eq!(
        (name.singular.as_str(), name.plural.as_str()),
        ("post_track_back", "post_track_backs")
    );
    assert_eq!(
        (name.collection.as_str(), name.human.as_str()),
        ("post/track_backs", "Track back")
    );
    let name = ModelName::in_namespace("Blog::Post", "Blog");
    assert_eq!(
        (name.route_key.as_str(), name.param_key.as_str()),
        ("posts", "post")
    );
    assert_eq!(ModelName::new("Sheep").route_key, "sheep_index");
}

#[test]
fn conversion_and_access() {
    let person = Person {
        id: Id::new(1),
        name: "Ann".into(),
        age: 30,
    };
    assert_eq!(person.to_partial_path(), "blog/people/person");
    assert_eq!(person.to_key().len(), 1);
    let built = Person::query().build(Person::new().set(Person::name, "Ann").set(Person::age, 30));
    assert!(built.to_key().is_none() && built.to_param().is_none());
    assert_eq!(
        person.values_at((Person::age, Person::name)),
        (30, "Ann".to_owned())
    );
    let names: Vec<_> = person
        .slice((Person::age, Person::name))
        .iter()
        .map(|(n, _)| *n)
        .collect();
    assert_eq!(names, ["age", "name"]);
}
