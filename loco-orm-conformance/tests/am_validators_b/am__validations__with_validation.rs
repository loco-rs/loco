//! `validations/with_validation_test.rb`. A validator is a type of its own: its options are its fields, and
//! `ModelValidator` or `EachValidator` says whether it checks a record or an attribute.

use std::cell::Cell;

use loco_orm::error::ErrorKind;
use loco_orm_conformance::prelude::*;

use crate::am__validations__inclusion_validation::{invalid, valid};

const ERROR_MESSAGE: &str = "Validation error from validator";
const OTHER_ERROR_MESSAGE: &str = "Validation error from other validator";

struct ValidatorThatAddsErrors;

impl<M: Model> ModelValidator<M> for ValidatorThatAddsErrors {
    fn validate(&self, record: &Validator<'_, M>) {
        record.add_with("base", ErrorKind::Invalid, ERROR_MESSAGE);
    }
}

struct OtherValidatorThatAddsErrors;

impl<M: Model> ModelValidator<M> for OtherValidatorThatAddsErrors {
    fn validate(&self, record: &Validator<'_, M>) {
        record.add_with("base", ErrorKind::Invalid, OTHER_ERROR_MESSAGE);
    }
}

struct ValidatorThatDoesNotAddErrors;

impl<M: Model> ModelValidator<M> for ValidatorThatDoesNotAddErrors {
    fn validate(&self, _: &Validator<'_, M>) {}
}

/// Its own copy of the options is all it can clear.
struct ValidatorThatClearsOptions {
    field: Cell<Option<&'static str>>,
}

impl<M: Model> ModelValidator<M> for ValidatorThatClearsOptions {
    fn validate(&self, _: &Validator<'_, M>) {
        self.field.set(None);
    }
}

struct ValidatorThatValidatesOptions {
    field: Option<&'static str>,
}

impl<M: Model> ModelValidator<M> for ValidatorThatValidatesOptions {
    fn validate(&self, record: &Validator<'_, M>) {
        if self.field == Some("first_name") {
            record.add_with("base", ErrorKind::Invalid, ERROR_MESSAGE);
        }
    }
}

struct ValidatorPerEachAttribute;

impl<M: Model> EachValidator<M, String> for ValidatorPerEachAttribute {
    fn validate_each(
        &self,
        record: &Validator<'_, M>,
        attribute: &'static str,
        value: Option<&String>,
    ) {
        let value = value.map_or("", String::as_str);
        record.add_with(attribute, ErrorKind::Invalid, format!("Value is {value}"));
    }
}

fn condition_is_true<M: Model>(_: &Draft<'_, M>) -> bool {
    true
}

#[model(primary_key = none, validate(with = ValidatorThatAddsErrors))]
struct TopicWithErrors {
    title: Option<String>,
}

#[tokio::test]
async fn am__validations__with_validation__test_validation_with_class_that_adds_errors() {
    let _cx = Cx::active_model().await;
    let topic = TopicWithErrors::new().validate();
    invalid("L62", &topic);
    check("L63", &topic.as_ref().unwrap_err().base().to_vec());
}

#[model(primary_key = none, validate(with = ValidatorThatDoesNotAddErrors))]
struct TopicWithoutErrors {
    title: Option<String>,
}

#[tokio::test]
async fn am__validations__with_validation__test_with_a_class_that_returns_valid() {
    let _cx = Cx::active_model().await;
    valid("L69", &TopicWithoutErrors::new().validate());
}

#[model(primary_key = none, validate(with = ValidatorThatAddsErrors), validate(with = OtherValidatorThatAddsErrors))]
struct TopicWithBoth {
    title: Option<String>,
}

#[tokio::test]
async fn am__validations__with_validation__test_with_multiple_classes() {
    let _cx = Cx::active_model().await;
    let topic = TopicWithBoth::new().validate();
    invalid("L75", &topic);
    check("L76", &topic.as_ref().unwrap_err().base().to_vec());
    check("L77", &topic.as_ref().unwrap_err().base().to_vec());
}

thread_local! {
    static SEEN: Cell<Option<&'static str>> = const { Cell::new(None) };
}

/// The mock: it keeps the option it was given when it is asked to validate.
struct MockValidator {
    foo: &'static str,
}

impl<M: Model> ModelValidator<M> for MockValidator {
    fn validate(&self, _: &Validator<'_, M>) {
        SEEN.set(Some(self.foo));
    }
}

#[model(primary_key = none, validate(with = MockValidator { foo: "bar" }, when = condition_is_true))]
struct TopicWithMock {
    title: Option<String>,
}

#[tokio::test]
async fn am__validations__with_validation__test_passes_all_configuration_options_to_the_validator_class(
) {
    // The validator's options are its fields: `foo` is looked at, `if:` belongs to the rule and `class:`
    // is the type.
    let _cx = Cx::active_model().await;
    let topic = TopicWithMock::new().validate();
    check_errors("L88", &topic);
    // `validator.verify`: it was called, with its option.
    let verified = SEEN.take() == Some("bar");
    check("L88", &(topic.is_ok() && verified));
}

#[model(primary_key = none, validate(with = ValidatorThatValidatesOptions { field: Some("first_name") }))]
struct TopicWithOption {
    title: Option<String>,
}

#[tokio::test]
async fn am__validations__with_validation__test_validates_with_with_options() {
    let _cx = Cx::active_model().await;
    let topic = TopicWithOption::new().validate();
    invalid("L95", &topic);
    check("L96", &topic.as_ref().unwrap_err().base().to_vec());
}

#[model(primary_key = none, validate(with = ValidatorThatClearsOptions { field: Cell::new(None) }, on = specific_context), validate(with = ValidatorThatAddsErrors, on = specific_context))]
struct TopicInContext {
    title: Option<String>,
}

#[tokio::test]
async fn am__validations__with_validation__test_validates_with_preserves_standard_options() {
    // Each validator is a value with fields of its own, so one cannot clear the options of the other:
    // there is no hash they share.
    let _cx = Cx::active_model().await;
    let topic = TopicInContext::new()
        .context(TopicInContextContext::SpecificContext)
        .validate();
    invalid("L102", &topic);
    valid("L103", &TopicInContext::new().validate());
}

#[model(primary_key = none, validate(with = ValidatorThatClearsOptions { field: Cell::new(Some("first_name")) }), validate(with = ValidatorThatValidatesOptions { field: Some("first_name") }))]
struct TopicWithClearedOption {
    title: Option<String>,
}

#[tokio::test]
async fn am__validations__with_validation__test_validates_with_preserves_validator_options() {
    let _cx = Cx::active_model().await;
    invalid("L109", &TopicWithClearedOption::new().validate());
}

/// `topic.validates_with(A, B, field: :first_name)`, on the record being checked.
fn validates_with_both(record: &Validator<'_, TopicInstance>) {
    record.validates_with(&ValidatorThatClearsOptions {
        field: Cell::new(Some("first_name")),
    });
    record.validates_with(&ValidatorThatValidatesOptions {
        field: Some("first_name"),
    });
}

#[model(primary_key = none, validate = validates_with_both)]
struct TopicInstance {
    title: Option<String>,
}

#[tokio::test]
async fn am__validations__with_validation__test_instance_validates_with_method_preserves_validator_options(
) {
    // Each validator is a value with fields of its own, so one cannot clear the options of the other:
    // there is no hash they share.
    let _cx = Cx::active_model().await;
    let topic = TopicInstance::new().validate();
    check("L115", &topic.as_ref().unwrap_err().base().to_vec());
}

#[model(primary_key = none)]
struct TopicEach {
    #[validate(with = ValidatorPerEachAttribute)]
    title: Option<String>,
    #[validate(with = ValidatorPerEachAttribute)]
    content: Option<String>,
}

#[tokio::test]
async fn am__validations__with_validation__test_validates_with_each_validator() {
    let _cx = Cx::active_model().await;
    let topic = TopicEach::new()
        .set(TopicEach::title, "Title")
        .set(TopicEach::content, "Content")
        .validate();
    invalid("L121", &topic);
    let errors = topic.unwrap_err();
    check("L122", &errors.on(TopicEach::title).to_vec());
    check("L123", &errors.on(TopicEach::content).to_vec());
}

#[model(primary_key = none)]
struct TopicAllowNil {
    #[validate(with = ValidatorPerEachAttribute, allow_nil)]
    title: Option<String>,
    #[validate(with = ValidatorPerEachAttribute, allow_nil)]
    content: Option<String>,
}

#[tokio::test]
async fn am__validations__with_validation__test_each_validator_skip_nil_values_if_allow_nil_is_set_to_true(
) {
    let _cx = Cx::active_model().await;
    let topic = TopicAllowNil::new()
        .set(TopicAllowNil::content, "")
        .validate();
    invalid("L141", &topic);
    let errors = topic.unwrap_err();
    check("L142", &errors.on(TopicAllowNil::title).to_vec());
    check("L143", &errors.on(TopicAllowNil::content).to_vec());
}

#[model(primary_key = none)]
struct TopicAllowBlank {
    #[validate(with = ValidatorPerEachAttribute, allow_blank)]
    title: Option<String>,
    #[validate(with = ValidatorPerEachAttribute, allow_blank)]
    content: Option<String>,
}

#[tokio::test]
async fn am__validations__with_validation__test_each_validator_skip_blank_values_if_allow_blank_is_set_to_true(
) {
    let _cx = Cx::active_model().await;
    let topic = TopicAllowBlank::new()
        .set(TopicAllowBlank::content, "")
        .validate();
    valid("L149", &topic);
    let errors = topic.err().unwrap_or_default();
    check("L150", &errors.on(TopicAllowBlank::title).to_vec());
    check("L151", &errors.on(TopicAllowBlank::content).to_vec());
}

/// `Topic#my_validation` and `Topic#my_validation_with_arg(attr)`: a function gets both the attribute and its value.
fn my_validation<M: Model>(
    record: &Validator<'_, M>,
    attribute: &'static str,
    value: Option<&String>,
) {
    if value.is_none() {
        record.add_message(attribute, "is missing");
    }
}

#[model(primary_key = none)]
struct TopicMethod {
    #[validate(with = my_validation)]
    title: Option<String>,
}

#[tokio::test]
async fn am__validations__with_validation__test_validates_with_can_validate_with_an_instance_method(
) {
    let _cx = Cx::active_model().await;
    let topic = TopicMethod::new().set(TopicMethod::title, "foo").validate();
    valid("L158", &topic);
    let errors = topic.err().unwrap_or_default();
    check("L159", &errors.on(TopicMethod::title).to_vec());

    let topic = TopicMethod::new().validate();
    invalid("L162", &topic);
    let errors = topic.unwrap_err();
    check("L163", &errors.on(TopicMethod::title).to_vec());
}

#[model(primary_key = none)]
struct TopicMethodWithArg {
    #[validate(with = my_validation)]
    title: Option<String>,
    #[validate(with = my_validation)]
    content: Option<String>,
}

#[tokio::test]
async fn am__validations__with_validation__test_optionally_pass_in_the_attribute_being_validated_when_validating_with_an_instance_method(
) {
    let _cx = Cx::active_model().await;
    let topic = TopicMethodWithArg::new()
        .set(TopicMethodWithArg::title, "foo")
        .validate();
    invalid("L170", &topic);
    let errors = topic.unwrap_err();
    check("L171", &errors.on(TopicMethodWithArg::title).to_vec());
    check("L172", &errors.on(TopicMethodWithArg::content).to_vec());
}
