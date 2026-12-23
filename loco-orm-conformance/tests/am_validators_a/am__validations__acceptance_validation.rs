//! `validations/acceptance_validation_test.rb`.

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

/// `validates_acceptance_of :terms_of_service`. Rails defines the attribute, which is not stored:
/// a `#[transient]` field.
#[model(primary_key = none)]
pub struct Topic {
    title: Option<String>,
    #[transient]
    #[validate(acceptance)]
    terms_of_service: Option<String>,
}

#[tokio::test]
async fn am__validations__acceptance_validation__test_terms_of_service_agreement_no_acceptance() {
    let _cx = Cx::active_model().await;
    let t = Topic::new().set(Topic::title, "We should not be confirmed");
    valid("L19", &t.validate());
}

#[tokio::test]
async fn am__validations__acceptance_validation__test_terms_of_service_agreement() {
    let _cx = Cx::active_model().await;
    let topic = |terms: &str| {
        Topic::new()
            .set(Topic::title, "We should be confirmed")
            .set(Topic::terms_of_service, terms)
            .validate()
    };
    let t = topic("");
    invalid("L27", &t);
    check("L28", &on(&t, Topic::terms_of_service));

    valid("L31", &topic("1"));
}

/// `validates_acceptance_of :eula, message: "must be abided"`.
#[model(primary_key = none)]
pub struct Eula {
    title: Option<String>,
    #[transient]
    #[validate(acceptance(message = "must be abided"))]
    eula: Option<String>,
}

#[tokio::test]
async fn am__validations__acceptance_validation__test_eula() {
    let _cx = Cx::active_model().await;
    let topic = |eula: &str| {
        Eula::new()
            .set(Eula::title, "We should be confirmed")
            .set(Eula::eula, eula)
            .validate()
    };
    let t = topic("");
    invalid("L39", &t);
    check("L40", &on(&t, Eula::eula));

    valid("L43", &topic("1"));
}

/// `validates_acceptance_of :terms_of_service, accept: "I agree."`.
#[model(primary_key = none)]
pub struct Agreed {
    title: Option<String>,
    #[transient]
    #[validate(acceptance(accept = "I agree."))]
    terms_of_service: Option<String>,
}

#[tokio::test]
async fn am__validations__acceptance_validation__test_terms_of_service_agreement_with_accept_value()
{
    let _cx = Cx::active_model().await;
    let topic = |terms: &str| {
        Agreed::new()
            .set(Agreed::title, "We should be confirmed")
            .set(Agreed::terms_of_service, terms)
            .validate()
    };
    let t = topic("");
    invalid("L51", &t);
    check("L52", &on(&t, Agreed::terms_of_service));

    valid("L55", &topic("I agree."));
}

/// `validates_acceptance_of :terms_of_service, accept: [1, "I concur."]`. The attribute is a text, so the
/// integer is its text.
#[model(primary_key = none)]
pub struct Concurred {
    title: Option<String>,
    #[transient]
    #[validate(acceptance(accept = ["1", "I concur."]))]
    terms_of_service: Option<String>,
}

#[tokio::test]
async fn am__validations__acceptance_validation__test_terms_of_service_agreement_with_multiple_accept_values(
) {
    let _cx = Cx::active_model().await;
    let topic = |terms: &str| {
        Concurred::new()
            .set(Concurred::title, "We should be confirmed")
            .set(Concurred::terms_of_service, terms)
            .validate()
    };
    let t = topic("");
    invalid("L63", &t);
    check("L64", &on(&t, Concurred::terms_of_service));

    valid("L67", &topic("1"));
    valid("L70", &topic("I concur."));
}

/// `Person.validates_acceptance_of :karma`, an attribute the class has.
#[model(primary_key = none)]
struct Person {
    #[validate(acceptance)]
    karma: Option<String>,
}

#[tokio::test]
async fn am__validations__acceptance_validation__test_validates_acceptance_of_for_ruby_class() {
    let _cx = Cx::active_model().await;
    let p = Person::new().set(Person::karma, "").validate();
    invalid("L80", &p);
    check("L81", &on(&p, Person::karma));

    valid("L84", &Person::new().set(Person::karma, "1").validate());
}

/// `validates_acceptance_of :terms_of_service` over a checkbox's `true`.
#[model(primary_key = none)]
pub struct Ticked {
    #[transient]
    #[validate(acceptance)]
    terms_of_service: Option<bool>,
}

#[tokio::test]
async fn am__validations__acceptance_validation__test_validates_acceptance_of_true() {
    let _cx = Cx::active_model().await;
    let t = Ticked::new().set(Ticked::terms_of_service, true);
    valid("L91", &t.validate());
}
