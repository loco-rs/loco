//! `validations/validates_test.rb`. `email: true` is `with = EmailValidator`: a validator is named by its
//! path, so a module is its namespace.

use loco_orm::error::{ErrorKind, ValidationErrors};
use loco_orm_conformance::prelude::*;

use crate::am__validations__inclusion_validation::{invalid, valid};

/// `EmailValidator`, `test/validators/email_validator.rb`.
#[derive(Default)]
struct EmailValidator {
    message: Option<&'static str>,
}

/// `Namespaced::EmailValidator`, `test/validators/namespaced/email_validator.rb`.
mod namespaced {
    use super::*;

    pub struct EmailValidator;

    impl<M: Model> EachValidator<M, String> for EmailValidator {
        fn validate_each(
            &self,
            record: &Validator<'_, M>,
            attribute: &'static str,
            value: Option<&String>,
        ) {
            super::EmailValidator::default().validate_each(record, attribute, value);
        }
    }
}

impl<M: Model> EachValidator<M, String> for EmailValidator {
    fn validate_each(
        &self,
        record: &Validator<'_, M>,
        attribute: &'static str,
        value: Option<&String>,
    ) {
        let email = regex::Regex::new(r"(?i)\A([^@\s]+)@((?:[-a-z0-9]+\.)+[a-z]{2,})\z").unwrap();
        if !value.is_some_and(|v| email.is_match(v)) {
            let message = self.message.unwrap_or("is not an email");
            record.add_with(attribute, ErrorKind::Invalid, message);
        }
    }
}

fn condition_is_true<M: Model>(_: &Draft<'_, M>) -> bool {
    true
}

fn condition_is_false<M: Model>(_: &Draft<'_, M>) -> bool {
    false
}

/// An `assert_equal [..], person.errors[:column]` after `person.valid?`.
fn on<C: loco_orm::error::ErrorKey>(key: &str, person: &Result<(), ValidationErrors>, column: C) {
    check_errors(key, person);
    let errors = person.as_ref().err().cloned().unwrap_or_default();
    check(key, &errors.on(column).to_vec());
}

#[model(primary_key = none)]
struct PersonEmptyMessage {
    #[validate(presence(message = ""))]
    title: Option<String>,
}

#[tokio::test]
async fn am__validations__validates__test_validates_with_messages_empty() {
    let _cx = Cx::active_model().await;
    let person = PersonEmptyMessage::new().validate();
    check_errors("L22", &person);
    check("L22", &person.is_ok());
}

#[model(primary_key = none)]
struct PersonNumber {
    #[validate(numericality)]
    title: Option<i64>,
}

#[tokio::test]
async fn am__validations__validates__test_validates_with_built_in_validation() {
    let _cx = Cx::active_model().await;
    on("L29", &PersonNumber::new().validate(), PersonNumber::title);
}

#[tokio::test]
async fn am__validations__validates__test_validates_with_attribute_specified_as_string() {
    let _cx = Cx::active_model().await;
    on("L36", &PersonNumber::new().validate(), PersonNumber::title);
    valid(
        "L40",
        &PersonNumber::new().set(PersonNumber::title, 123).validate(),
    );
}

#[model(primary_key = none)]
struct PersonSalary {
    #[validate(numericality(message = "my custom message"))]
    salary: Option<i64>,
}

#[tokio::test]
async fn am__validations__validates__test_validates_with_built_in_validation_and_options() {
    let _cx = Cx::active_model().await;
    on("L47", &PersonSalary::new().validate(), PersonSalary::salary);
}

#[model(primary_key = none)]
struct PersonEmail {
    #[validate(with = EmailValidator::default())]
    karma: Option<String>,
}

#[tokio::test]
async fn am__validations__validates__test_validates_with_validator_class() {
    let _cx = Cx::active_model().await;
    on("L54", &PersonEmail::new().validate(), PersonEmail::karma);
}

#[model(primary_key = none)]
struct PersonNamespacedEmail {
    #[validate(with = namespaced::EmailValidator)]
    karma: Option<String>,
}

#[tokio::test]
async fn am__validations__validates__test_validates_with_namespaced_validator_class() {
    let _cx = Cx::active_model().await;
    on(
        "L61",
        &PersonNamespacedEmail::new().validate(),
        PersonNamespacedEmail::karma,
    );
}

#[model(primary_key = none)]
struct PersonLocalIf {
    #[validate(presence)]
    #[validate(with = EmailValidator::default(), when = condition_is_false)]
    karma: Option<String>,
}

#[tokio::test]
async fn am__validations__validates__test_validates_with_if_as_local_conditions() {
    let _cx = Cx::active_model().await;
    on(
        "L68",
        &PersonLocalIf::new().validate(),
        PersonLocalIf::karma,
    );
}

#[model(primary_key = none)]
struct PersonSharedIf {
    #[validate(presence, with = EmailValidator::default(), when = condition_is_false)]
    karma: Option<String>,
}

#[tokio::test]
async fn am__validations__validates__test_validates_with_if_as_shared_conditions() {
    let _cx = Cx::active_model().await;
    valid("L74", &PersonSharedIf::new().validate());
}

#[model(primary_key = none)]
struct PersonLocalUnless {
    #[validate(presence)]
    #[validate(with = EmailValidator::default(), unless = condition_is_true)]
    karma: Option<String>,
}

#[tokio::test]
async fn am__validations__validates__test_validates_with_unless_as_local_conditions() {
    let _cx = Cx::active_model().await;
    on(
        "L81",
        &PersonLocalUnless::new().validate(),
        PersonLocalUnless::karma,
    );
}

#[model(primary_key = none)]
struct PersonSharedUnless {
    #[validate(presence, with = EmailValidator::default(), unless = condition_is_true)]
    karma: Option<String>,
}

#[tokio::test]
async fn am__validations__validates__test_validates_with_unless_shared_conditions() {
    let _cx = Cx::active_model().await;
    valid("L87", &PersonSharedUnless::new().validate());
}

#[model(primary_key = none)]
struct PersonAllowNil {
    #[validate(length(minimum = 20), with = EmailValidator::default(), allow_nil)]
    karma: Option<String>,
}

#[tokio::test]
async fn am__validations__validates__test_validates_with_allow_nil_shared_conditions() {
    let _cx = Cx::active_model().await;
    valid("L93", &PersonAllowNil::new().validate());
}

#[model(primary_key = none)]
struct PersonRegexp {
    #[validate(format = "positive|negative")]
    karma: Option<String>,
}

#[tokio::test]
async fn am__validations__validates__test_validates_with_regexp() {
    let _cx = Cx::active_model().await;
    let person = PersonRegexp::new().validate();
    invalid("L99", &person);
    let errors = person.unwrap_err();
    check("L100", &errors.on(PersonRegexp::karma).to_vec());
    valid(
        "L102",
        &PersonRegexp::new()
            .set(PersonRegexp::karma, "positive")
            .validate(),
    );
}

#[model(primary_key = none)]
struct PersonGender {
    #[validate(inclusion = ["m", "f"])]
    gender: Option<String>,
}

#[tokio::test]
async fn am__validations__validates__test_validates_with_array() {
    let _cx = Cx::active_model().await;
    let person = PersonGender::new().validate();
    invalid("L108", &person);
    let errors = person.unwrap_err();
    check("L109", &errors.on(PersonGender::gender).to_vec());
    valid(
        "L111",
        &PersonGender::new()
            .set(PersonGender::gender, "m")
            .validate(),
    );
}

#[model(primary_key = none)]
struct PersonRange {
    #[validate(length(within = 6..=20))]
    karma: Option<String>,
}

#[tokio::test]
async fn am__validations__validates__test_validates_with_range() {
    let _cx = Cx::active_model().await;
    let person = PersonRange::new().validate();
    invalid("L117", &person);
    let errors = person.unwrap_err();
    check("L118", &errors.on(PersonRange::karma).to_vec());
    valid(
        "L120",
        &PersonRange::new()
            .set(PersonRange::karma, "something")
            .validate(),
    );
}

#[model(primary_key = none)]
struct PersonEmailMessage {
    #[validate(with = EmailValidator { message: Some("my custom message") })]
    karma: Option<String>,
}

#[tokio::test]
async fn am__validations__validates__test_validates_with_validator_class_and_options() {
    let _cx = Cx::active_model().await;
    on(
        "L127",
        &PersonEmailMessage::new().validate(),
        PersonEmailMessage::karma,
    );
}

/// `PersonWithValidator::PresenceValidator`.
struct LocalPresence {
    custom: &'static str,
}

impl<M: Model> EachValidator<M, String> for LocalPresence {
    fn validate_each(
        &self,
        record: &Validator<'_, M>,
        attribute: &'static str,
        value: Option<&String>,
    ) {
        if value.is_none_or(|v| v.trim().is_empty()) {
            let message = format!("Local validator{}", self.custom);
            record.add_with(attribute, ErrorKind::Invalid, message);
        }
    }
}

/// `PersonWithValidator::LikeValidator`.
struct LikeValidator {
    with: &'static str,
}

impl<M: Model> EachValidator<M, String> for LikeValidator {
    fn validate_each(
        &self,
        record: &Validator<'_, M>,
        attribute: &'static str,
        value: Option<&String>,
    ) {
        if !value.is_some_and(|v| v.contains(self.with)) {
            record.add_message(
                attribute,
                format!("does not appear to be like {}", self.with),
            );
        }
    }
}

#[model(primary_key = none)]
struct PersonLocal {
    #[validate(with = LocalPresence { custom: "" })]
    title: Option<String>,
}

#[tokio::test]
async fn am__validations__validates__test_validates_with_included_validator() {
    let _cx = Cx::active_model().await;
    on("L142", &PersonLocal::new().validate(), PersonLocal::title);
}

#[model(primary_key = none)]
struct PersonLocalCustom {
    #[validate(with = LocalPresence { custom: " please" })]
    title: Option<String>,
}

#[tokio::test]
async fn am__validations__validates__test_validates_with_included_validator_and_options() {
    let _cx = Cx::active_model().await;
    on(
        "L149",
        &PersonLocalCustom::new().validate(),
        PersonLocalCustom::title,
    );
}

#[model(primary_key = none)]
struct PersonLike {
    #[validate(with = LikeValidator { with: "Mr." })]
    title: Option<String>,
}

#[tokio::test]
async fn am__validations__validates__test_validates_with_included_validator_and_wildcard_shortcut()
{
    let _cx = Cx::active_model().await;
    on(
        "L158",
        &PersonLike::new()
            .set(PersonLike::title, "Ms. Pacman")
            .validate(),
        PersonLike::title,
    );
}

/// `message:` belongs to the rule.
#[model(primary_key = none)]
pub struct TopicConfirm {
    #[validate(confirmation(message = "Y U NO CONFIRM"))]
    title: Option<String>,
    #[transient]
    title_confirmation: Option<String>,
}

#[tokio::test]
async fn am__validations__validates__test_defining_extra_default_keys_for_validates() {
    let _cx = Cx::active_model().await;
    let topic = TopicConfirm::new()
        .set(TopicConfirm::title, "What's happening")
        .set(TopicConfirm::title_confirmation, "Not this")
        .validate();
    invalid("L166", &topic);
    let errors = topic.unwrap_err();
    check(
        "L167",
        &errors.on(TopicConfirm::title_confirmation).to_vec(),
    );
}
