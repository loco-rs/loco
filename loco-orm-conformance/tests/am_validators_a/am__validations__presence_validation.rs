//! `validations/presence_validation_test.rb`.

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

/// `validates_presence_of :title, :content`.
#[model(primary_key = none)]
struct Topic {
    #[validate(presence)]
    title: Option<String>,
    #[validate(presence)]
    content: Option<String>,
}

#[tokio::test]
async fn am__validations__presence_validation__test_validate_presences() {
    let _cx = Cx::active_model().await;
    let t = Topic::new().validate();
    invalid("L20", &t);
    check("L21", &on(&t, Topic::title));
    check("L22", &on(&t, Topic::content));

    let topic = |content: &str| {
        Topic::new()
            .set(Topic::title, "something")
            .set(Topic::content, content)
            .validate()
    };
    let t = topic("   ");
    invalid("L27", &t);
    check("L28", &on(&t, Topic::content));

    valid("L32", &topic("like stuff"));
}

/// `validates_presence_of %w(title content)`: a list of names and an array of them are the same rules here.
#[tokio::test]
async fn am__validations__presence_validation__test_accepts_array_arguments() {
    let _cx = Cx::active_model().await;
    let t = Topic::new().validate();
    invalid("L38", &t);
    check("L39", &on(&t, Topic::title));
    check("L40", &on(&t, Topic::content));
}

/// `Person.validates_presence_of :karma, message: ".."`.
#[model(primary_key = none)]
struct QuotedPerson {
    #[validate(presence(message = "This string contains 'single' and \"double\" quotes"))]
    karma: Option<String>,
}

#[tokio::test]
async fn am__validations__presence_validation__test_validates_acceptance_of_with_custom_error_using_quotes(
) {
    let _cx = Cx::active_model().await;
    let p = QuotedPerson::new().validate();
    invalid("L46", &p);
    check("L47", &on(&p, QuotedPerson::karma).last());
}

/// `Person.validates_presence_of :karma`.
#[model(primary_key = none)]
struct Person {
    #[validate(presence)]
    karma: Option<String>,
}

#[tokio::test]
async fn am__validations__presence_validation__test_validates_presence_of_for_ruby_class() {
    let _cx = Cx::active_model().await;
    let p = Person::new().validate();
    invalid("L54", &p);
    check("L56", &on(&p, Person::karma));

    valid("L59", &Person::new().set(Person::karma, "Cold").validate());
}

/// `validates_presence_of :title, allow_nil: true`.
#[model(primary_key = none)]
struct TopicNil {
    #[validate(presence, allow_nil)]
    title: Option<String>,
}

#[tokio::test]
async fn am__validations__presence_validation__test_validates_presence_of_with_allow_nil_option() {
    let _cx = Cx::active_model().await;
    let topic = |title: Option<&str>| {
        TopicNil::new()
            .set(TopicNil::title, title.map(str::to_owned))
            .validate()
    };
    valid("L78", &topic(Some("something")));

    let t = topic(Some(""));
    invalid("L81", &t);
    check("L82", &on(&t, TopicNil::title));

    let t = topic(Some("  "));
    invalid("L85", &t);
    check("L86", &on(&t, TopicNil::title));

    valid("L89", &topic(None));
}

/// `validates_presence_of :title, allow_blank: true`.
#[model(primary_key = none)]
struct TopicBlank {
    #[validate(presence, allow_blank)]
    title: Option<String>,
}

#[tokio::test]
async fn am__validations__presence_validation__test_validates_presence_of_with_allow_blank_option()
{
    let _cx = Cx::active_model().await;
    let topic = |title: Option<&str>| {
        TopicBlank::new()
            .set(TopicBlank::title, title.map(str::to_owned))
            .validate()
    };
    valid("L96", &topic(Some("something")));
    valid("L99", &topic(Some("")));
    valid("L102", &topic(Some("  ")));
    valid("L105", &topic(None));
}
