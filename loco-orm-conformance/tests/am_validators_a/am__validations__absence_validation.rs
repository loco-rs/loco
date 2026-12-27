//! `validations/absence_validation_test.rb`.

use loco_orm::error::{ErrorKey, ValidationErrors};
use loco_orm_conformance::prelude::*;

type Checked = Result<(), ValidationErrors>;

/// `t.errors[column]`.
fn on<C: ErrorKey>(r: &Checked, column: C) -> Vec<&str> {
    r.as_ref()
        .err()
        .map(|e| e.on(column).to_vec())
        .unwrap_or_default()
}

/// `assert_predicate t, :valid?` at `key`.
fn valid(key: &str, t: &Checked) {
    check_errors(key, t);
    check(key, &t.is_ok());
}

/// `assert_predicate t, :invalid?` at `key`.
fn invalid(key: &str, t: &Checked) {
    check_errors(key, t);
    check(key, &t.is_err());
}

/// `validates_absence_of :title, :content`.
#[model(primary_key = none)]
struct Topic {
    #[validate(absence)]
    title: Option<String>,
    #[validate(absence)]
    content: Option<String>,
}

fn topic(title: &str, content: &str) -> Checked {
    Topic::new()
        .set(Topic::title, title)
        .set(Topic::content, content)
        .validate()
}

#[tokio::test]
async fn am__validations__absence_validation__test_validates_absence_of() {
    let _cx = Cx::active_model().await;
    let t = topic("foo", "bar");
    invalid("L20", &t);
    check("L21", &on(&t, Topic::title));
    check("L22", &on(&t, Topic::content));

    let t = topic("", "something");
    invalid("L25", &t);
    check("L26", &on(&t, Topic::content));
    check("L27", &on(&t, Topic::title));

    valid("L29", &topic("", ""));
}

/// `validates_absence_of %w(title content)`: a list of names and an array of them are the same rules here.
#[tokio::test]
async fn am__validations__absence_validation__test_validates_absence_of_with_array_arguments() {
    let _cx = Cx::active_model().await;
    let t = topic("foo", "bar");
    invalid("L37", &t);
    check("L38", &on(&t, Topic::title));
    check("L39", &on(&t, Topic::content));
}

/// `Person.validates_absence_of :karma, message: ".."`.
#[model(primary_key = none)]
struct QuotedPerson {
    #[validate(absence(message = "This string contains 'single' and \"double\" quotes"))]
    karma: Option<String>,
}

#[tokio::test]
async fn am__validations__absence_validation__test_validates_absence_of_with_custom_error_using_quotes(
) {
    let _cx = Cx::active_model().await;
    let p = QuotedPerson::new()
        .set(QuotedPerson::karma, "good")
        .validate();
    invalid("L46", &p);
    check("L47", &on(&p, QuotedPerson::karma).last());
}

/// `Person.validates_absence_of :karma`.
#[model(primary_key = none)]
struct Person {
    #[validate(absence)]
    karma: Option<String>,
}

#[tokio::test]
async fn am__validations__absence_validation__test_validates_absence_of_for_ruby_class() {
    let _cx = Cx::active_model().await;
    let p = Person::new().set(Person::karma, "good").validate();
    invalid("L54", &p);
    check("L55", &on(&p, Person::karma));

    valid(
        "L57",
        &Person::new().set(Person::karma, None::<String>).validate(),
    );
}
