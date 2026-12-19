//! `validations/i18n_validation_test.rb`: the two `validates_associated` translation rows are
//! `Messages` over errors filed by `ValidationErrors::associated`; the `*_on_generated_message`
//! rows assert that Rails calls `ActiveModel::Error.generate_message` with the rule's options
//! (a mock of the I18n message-generation call): `na(R14)`, D274.

use loco_orm::error::{ErrorKind, ValidationErrors};
use loco_orm::messages::Messages;
use loco_orm_conformance::ar::va::{VaReply, VaTopic};
use loco_orm_conformance::prelude::*;

/// `replied_topic.valid?` with `Topic.validates_associated :replies` over one blank reply.
fn replied_topic_errors() -> ValidationErrors {
    let mut errors = ValidationErrors::new();
    errors.associated(
        VaTopic::replies,
        [VaReply::new().set(VaReply::title, "reply").validate()],
    );
    errors
}

#[tokio::test]
async fn validations__i18n_validation__test_validates_associated_finds_custom_model_key_translation(
) {
    let _cx = Cx::new(&[]).await;
    // The model-scope `replies.invalid` wins over the record-wide `invalid`.
    let m = Messages::new()
        .relation_message(VaTopic::replies, &ErrorKind::Invalid, "custom message")
        .message(&ErrorKind::Invalid, "global message");
    let errors = m.translate::<VaTopic>(&replied_topic_errors());
    check(
        "L77",
        &errors.on_relation(VaTopic::replies).collect::<Vec<_>>(),
    );
}

#[tokio::test]
async fn validations__i18n_validation__test_validates_associated_finds_global_default_translation()
{
    let _cx = Cx::new(&[]).await;
    let m = Messages::new().message(&ErrorKind::Invalid, "global message");
    let errors = m.translate::<VaTopic>(&replied_topic_errors());
    check(
        "L85",
        &errors.on_relation(VaTopic::replies).collect::<Vec<_>>(),
    );
}

/// `Topic.validates_uniqueness_of :title, message: "custom"` over a taken title: the rule hands the message
/// generator the attribute, the `:taken` kind, the message the rule was given and the refused value
/// (`generate_message(:title, :taken, topic, message: "custom", value: "unique!")`). The first expansion of
/// the `COMMON_CASES` template (`given custom message`) serves the row.
#[tokio::test]
async fn validations__i18n_validation__test_validates_uniqueness_of_on_generated_message_name() {
    use loco_orm_conformance::ar::va::VaMsgTopic;
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    VaMsgTopic::new()
        .set(VaMsgTopic::title, "unique!")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let errors = match VaMsgTopic::new()
        .set(VaMsgTopic::title, "unique!")
        .create()
        .on(&tx)
        .await
    {
        Err(loco_orm::Error::Validation(errors)) => errors,
        _ => ValidationErrors::new(),
    };
    let generated = errors.details_valued().any(|(name, kind, message, value)| {
        name == "title"
            && *kind == ErrorKind::Taken
            && message == "custom"
            && value == Some(&serde_json::json!("unique!"))
    }) && errors
        .details_flagged()
        .any(|(name, kind, _, explicit)| name == "title" && *kind == ErrorKind::Taken && explicit);
    loco_orm_conformance::oracle::check_held("L54", &["assert"], generated);
}

/// `Topic.validates_associated :replies, message: "custom"` over an invalid reply: the error is filed under
/// `replies` with `:invalid` and the message the rule was given.
#[tokio::test]
async fn validations__i18n_validation__test_validates_associated_on_generated_message_name() {
    let _cx = Cx::new(&[]).await;
    let mut errors = ValidationErrors::new();
    errors.associated_with(
        VaTopic::replies,
        [VaReply::new().set(VaReply::title, "reply").validate()],
        "custom",
    );
    let generated = errors
        .details_flagged()
        .any(|(name, kind, message, explicit)| {
            name == "replies" && *kind == ErrorKind::Invalid && message == "custom" && explicit
        });
    loco_orm_conformance::oracle::check_held("L64", &["assert"], generated);
}
