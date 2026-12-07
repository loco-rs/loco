//! `validations/i18n_validation_test.rb`: the two `validates_associated` translation rows are
//! `Messages` over errors filed by `ValidationErrors::associated`; the `*_on_generated_message`
//! rows assert that Rails calls `ActiveModel::Error.generate_message` with the rule's options
//! (a mock), and loco-orm has no such call to observe (known gap `i18n-generate-message-hook`).

use loco_orm::error::{ErrorKind, ValidationErrors};
use loco_orm::messages::Messages;
use loco_orm_conformance::ar::va::{VaReply, VaTopic};
use loco_orm_conformance::oracle::{known_gap, Dialect};
use loco_orm_conformance::prelude::*;

fn gap(slug: &str) -> bool {
    known_gap(Dialect::Sqlite, slug) || known_gap(Dialect::Postgres, slug)
}

/// `replied_topic.valid?` with `Topic.validates_associated :replies` over one blank reply.
fn replied_topic_errors() -> ValidationErrors {
    let mut errors = ValidationErrors::new();
    errors.associated(VaTopic::replies, [VaReply::new().title("reply").validate()]);
    errors
}

#[tokio::test]
async fn validations__i18n_validation__test_validates_uniqueness_of_on_generated_message_name() {
    // Rails L51
    if gap("i18n-generate-message-hook") {
        return;
    }
    unreachable!("known gap: i18n-generate-message-hook");
}

#[tokio::test]
async fn validations__i18n_validation__test_validates_associated_on_generated_message_name() {
    // Rails L62
    if gap("i18n-generate-message-hook") {
        return;
    }
    unreachable!("known gap: i18n-generate-message-hook");
}

#[tokio::test]
async fn validations__i18n_validation__test_validates_associated_finds_custom_model_key_translation(
) {
    let cx = Cx::new(&[]).await;
    let _tx = cx.tx().await;
    // The model-scope `replies.invalid` wins over the record-wide `invalid`.
    let m = Messages::new()
        .relation_message(VaTopic::replies, &ErrorKind::Invalid, "custom message")
        .message(&ErrorKind::Invalid, "global message");
    let errors = m.translate::<VaTopic>(&replied_topic_errors());
    check("L77", &errors.on_relation(VaTopic::replies).collect::<Vec<_>>());
}

#[tokio::test]
async fn validations__i18n_validation__test_validates_associated_finds_global_default_translation()
{
    let cx = Cx::new(&[]).await;
    let _tx = cx.tx().await;
    let m = Messages::new().message(&ErrorKind::Invalid, "global message");
    let errors = m.translate::<VaTopic>(&replied_topic_errors());
    check("L85", &errors.on_relation(VaTopic::replies).collect::<Vec<_>>());
}
