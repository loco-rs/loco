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
    errors.associated(VaTopic::replies, [VaReply::new().title("reply").validate()]);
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
