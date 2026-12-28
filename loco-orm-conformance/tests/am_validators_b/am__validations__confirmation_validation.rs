//! `validations/confirmation_validation_test.rb`.

use loco_orm::messages::Messages;
use loco_orm_conformance::prelude::*;

use crate::am__validations__inclusion_validation::{invalid, valid};

/// `Topic.validates_confirmation_of(:title)`. Rails defines `title_confirmation`; here it is a transient field.
#[model(primary_key = none)]
pub struct Topic {
    #[validate(confirmation)]
    title: Option<String>,
    #[transient]
    title_confirmation: Option<String>,
    author_name: Option<String>,
}

#[tokio::test]
async fn am__validations__confirmation_validation__test_no_title_confirmation() {
    let _cx = Cx::active_model().await;
    let t = Topic::new().set(Topic::author_name, "Plutarch");
    valid("L17", &t.validate());

    let t = Topic::new()
        .set(Topic::author_name, "Plutarch")
        .set(Topic::title_confirmation, "Parallel Lives");
    invalid("L20", &t.validate());

    let t = Topic::new()
        .set(Topic::author_name, "Plutarch")
        .set(Topic::title_confirmation, None::<String>)
        .set(Topic::title, "Parallel Lives");
    valid("L24", &t.validate());

    let t = Topic::new()
        .set(Topic::author_name, "Plutarch")
        .set(Topic::title, "Parallel Lives")
        .set(Topic::title_confirmation, "Parallel Lives");
    valid("L27", &t.validate());
}

#[tokio::test]
async fn am__validations__confirmation_validation__test_title_confirmation() {
    let _cx = Cx::active_model().await;
    let topic = |confirmation: &str| {
        Topic::new()
            .set(Topic::title, "We should be confirmed")
            .set(Topic::title_confirmation, confirmation)
            .validate()
    };
    invalid("L34", &topic(""));
    valid("L37", &topic("We should be confirmed"));
}

/// `Topic.validates_confirmation_of(:approved)`.
#[model(primary_key = none)]
pub struct TopicApproved {
    #[validate(confirmation)]
    approved: Option<bool>,
    #[transient]
    approved_confirmation: Option<bool>,
}

#[tokio::test]
async fn am__validations__confirmation_validation__test_validates_confirmation_of_with_boolean_attribute(
) {
    let _cx = Cx::active_model().await;
    let topic = |confirmation: Option<bool>| {
        TopicApproved::new()
            .set(TopicApproved::approved, true)
            .set(TopicApproved::approved_confirmation, confirmation)
            .validate()
    };
    valid("L44", &topic(None));
    invalid("L47", &topic(Some(false)));
    valid("L50", &topic(Some(true)));
}

/// `Person.validates_confirmation_of :karma`.
#[model(primary_key = none)]
pub struct Person {
    #[validate(confirmation)]
    karma: Option<String>,
    #[transient]
    karma_confirmation: Option<String>,
}

#[tokio::test]
async fn am__validations__confirmation_validation__test_validates_confirmation_of_for_ruby_class() {
    let _cx = Cx::active_model().await;
    let p = Person::new().set(Person::karma_confirmation, "None");
    let r = p.validate();
    invalid("L58", &r);
    check(
        "L60",
        &r.unwrap_err().on(Person::karma_confirmation).to_vec(),
    );
    let p = Person::new()
        .set(Person::karma_confirmation, "None")
        .set(Person::karma, "None");
    valid("L63", &p.validate());
}

/// The translation is Rails' `activemodel.attributes.topic.title`.
#[tokio::test]
async fn am__validations__confirmation_validation__test_title_confirmation_with_i18n_attribute() {
    let _cx = Cx::active_model().await;
    let messages = Messages::new().attribute_name(Topic::title, "Test Title");
    let t = Topic::new()
        .set(Topic::title, "We should be confirmed")
        .set(Topic::title_confirmation, "")
        .validate()
        .map_err(|errors| messages.translate::<Topic>(&errors));
    invalid("L79", &t);
    check(
        "L80",
        &t.unwrap_err().on(Topic::title_confirmation).to_vec(),
    );
}

/// A record with a reader and a writer of its own for the confirmation.
#[model(primary_key = none)]
pub struct Own {
    #[validate(confirmation)]
    title: Option<String>,
    #[transient]
    title_confirmation: Option<String>,
}

trait OwnConfirmation {
    fn title_confirmation(&self) -> &'static str;
    fn set_title_confirmation(&mut self, value: &str);
}

impl OwnConfirmation for Own {
    fn title_confirmation(&self) -> &'static str {
        "expected title"
    }

    fn set_title_confirmation(&mut self, _value: &str) {
        self.title_confirmation = Some("expected title".to_owned());
    }
}

#[tokio::test]
async fn am__validations__confirmation_validation__test_does_not_override_confirmation_reader_if_present(
) {
    // The rule defines no reader, so nothing could replace the model's own. That is all that is left of
    // the test.
    let _cx = Cx::active_model().await;
    let model = Own {
        title: None,
        title_confirmation: None,
    };
    check("L98", &model.title_confirmation());
}

#[tokio::test]
async fn am__validations__confirmation_validation__test_does_not_override_confirmation_writer_if_present(
) {
    // The rule defines no writer, so nothing could replace the model's own. That is all that is left of
    // the test.
    let _cx = Cx::active_model().await;
    let mut model = Own {
        title: None,
        title_confirmation: None,
    };
    model.set_title_confirmation("new title");
    check("L115", &model.title_confirmation);
}

/// `Topic.validates_confirmation_of(:title, case_sensitive: true)`.
#[model(primary_key = none)]
pub struct TopicCaseSensitive {
    #[validate(confirmation(case_sensitive = true))]
    title: Option<String>,
    #[transient]
    title_confirmation: Option<String>,
}

#[tokio::test]
async fn am__validations__confirmation_validation__test_title_confirmation_with_case_sensitive_option_true(
) {
    let _cx = Cx::active_model().await;
    let t = TopicCaseSensitive::new()
        .set(TopicCaseSensitive::title, "title")
        .set(TopicCaseSensitive::title_confirmation, "Title");
    invalid("L123", &t.validate());
}

/// `Topic.validates_confirmation_of(:title, case_sensitive: false)`.
#[model(primary_key = none)]
pub struct TopicCaseInsensitive {
    #[validate(confirmation(case_sensitive = false))]
    title: Option<String>,
    #[transient]
    title_confirmation: Option<String>,
}

#[tokio::test]
async fn am__validations__confirmation_validation__test_title_confirmation_with_case_sensitive_option_false(
) {
    let _cx = Cx::active_model().await;
    let t = TopicCaseInsensitive::new()
        .set(TopicCaseInsensitive::title, "title")
        .set(TopicCaseInsensitive::title_confirmation, "Title");
    valid("L130", &t.validate());
}
