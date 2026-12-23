//! `validations/validations_context_test.rb`. A validator is a type of its own, shared by the models.

use loco_orm_conformance::oracle::Dialect as OracleDialect;
use loco_orm_conformance::prelude::*;

use crate::am__validations__inclusion_validation::{invalid, valid};

const ERROR_MESSAGE: &str = "Validation error from validator";
const ANOTHER_ERROR_MESSAGE: &str = "Another validation error from validator";

struct ValidatorThatAddsErrors;

impl<M: Model> ModelValidator<M> for ValidatorThatAddsErrors {
    fn validate(&self, record: &Validator<'_, M>) {
        record.base(ERROR_MESSAGE);
    }
}

struct AnotherValidatorThatAddsErrors;

impl<M: Model> ModelValidator<M> for AnotherValidatorThatAddsErrors {
    fn validate(&self, record: &Validator<'_, M>) {
        record.base(ANOTHER_ERROR_MESSAGE);
    }
}

/// `Topic.validates_with(ValidatorThatAddsErrors, on: :create)`.
#[model(primary_key = none, validate(with = ValidatorThatAddsErrors, on = create))]
struct TopicOnCreate {
    title: Option<String>,
}

/// `Topic.validates_with(ValidatorThatAddsErrors, on: :update)`.
#[model(primary_key = none, validate(with = ValidatorThatAddsErrors, on = update))]
struct TopicOnUpdate {
    title: Option<String>,
}

/// `Topic.validates_with(ValidatorThatAddsErrors, on: [:context1, :context2])`.
#[model(primary_key = none, validate(with = ValidatorThatAddsErrors, on = [context1, context2]))]
struct TopicOnEither {
    title: Option<String>,
}

/// `Topic.validates_with(.., on: :context1)` and `Topic.validates_with(.., on: :context2)`.
#[model(
    primary_key = none,
    validate(with = ValidatorThatAddsErrors, on = context1),
    validate(with = AnotherValidatorThatAddsErrors, on = context2)
)]
struct TopicOnEach {
    title: Option<String>,
}

#[tokio::test]
async fn am__validations__validations_context__test_with_a_class_that_adds_errors_on_create_and_validating_a_new_model_with_no_arguments(
) {
    let _cx = Cx::active_model().await;
    let topic = TopicOnCreate::new().validate();
    // A plain `validate()` of a new record is Active Record's: in the create context.
    if known_gap(OracleDialect::Sqlite, "validate-without-context")
        || known_gap(OracleDialect::Postgres, "validate-without-context")
    {
        return;
    }
    valid("L30", &topic);
}

#[tokio::test]
async fn am__validations__validations_context__test_with_a_class_that_adds_errors_on_update_and_validating_a_new_model(
) {
    let _cx = Cx::active_model().await;
    valid("L36", &TopicOnUpdate::new().validate());
}

#[tokio::test]
async fn am__validations__validations_context__test_with_a_class_that_adds_errors_on_create_and_validating_a_new_model(
) {
    let _cx = Cx::active_model().await;
    let topic = TopicOnCreate::new().validate();
    invalid("L42", &topic);
    check("L43", &topic.unwrap_err().base().to_vec());
}

#[tokio::test]
async fn am__validations__validations_context__test_with_a_class_that_adds_errors_on_multiple_contexts_and_validating_a_new_model(
) {
    let _cx = Cx::active_model().await;
    valid("L50", &TopicOnEither::new().validate());

    let topic = TopicOnEither::new()
        .context(TopicOnEitherContext::Context1)
        .validate();
    invalid("L52", &topic);
    check("L53", &topic.unwrap_err().base().to_vec());

    let topic = TopicOnEither::new()
        .context(TopicOnEitherContext::Context2)
        .validate();
    invalid("L55", &topic);
    check("L56", &topic.unwrap_err().base().to_vec());
}

#[tokio::test]
async fn am__validations__validations_context__test_with_a_class_that_validating_a_model_for_a_multiple_contexts(
) {
    let _cx = Cx::active_model().await;
    valid("L64", &TopicOnEach::new().validate());

    let topic = TopicOnEach::new()
        .context(TopicOnEachContext::Context1)
        .context(TopicOnEachContext::Context2)
        .validate();
    invalid("L66", &topic);
    let errors = topic.unwrap_err();
    check("L67", &errors.base().to_vec());
    check("L68", &errors.base().to_vec());
}
