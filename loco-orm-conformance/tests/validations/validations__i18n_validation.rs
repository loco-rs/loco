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
    let replies = [VaReply::new().set(VaReply::title, "reply")];
    let topic = VaTopic::new().validate_children(VaTopic::replies.holding(&replies));
    topic.unwrap_err()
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

/// Rails' `COMMON_CASES`, one `Topic` per case: the rule with that case's options.
macro_rules! unique_topic {
    ($name:ident, $(#[$rule:meta])+) => {
        #[loco_orm::model(table_name = "topics")]
        pub struct $name {
            pub id: loco_orm::Id<$name>,
            $(#[$rule])+
            pub title: Option<String>,
        }
        impl $name {
            /// What the rule hands the message generator for the taken title: the `:taken` kind, the refused
            /// value, and the message (`custom`, or the catalog's when the rule gives none).
            async fn generates(tx: &loco_orm::Transaction<'_>, custom: Option<&str>) -> bool {
                let r = $name::new()
                    .set($name::title, "unique!")
                    .create()
                    .on(tx)
                    .await;
                let Err(loco_orm::Error::Validation(errors)) = r else {
                    return false;
                };
                let valued: Vec<_> = errors.details_valued().collect();
                let flagged: Vec<_> = errors.details_flagged().collect();
                matches!(valued[..], [(name, kind, message, value)]
                    if name == "title"
                        && *kind == ErrorKind::Taken
                        && message == custom.unwrap_or("has already been taken")
                        && value == Some(&serde_json::json!("unique!")))
                    && matches!(flagged[..], [(_, _, _, explicit)] if explicit == custom.is_some())
            }
        }
    };
}
unique_topic!(NoOptions, #[validate(uniqueness)]);
unique_topic!(CustomMessage, #[validate(uniqueness(message = "custom"))]);
unique_topic!(IfCondition, #[validate(uniqueness, when = |_| true)]);
unique_topic!(UnlessCondition, #[validate(uniqueness, unless = |_| false)]);
unique_topic!(OnCondition, #[validate(uniqueness, on = [create, update])]);

/// Five of the six `COMMON_CASES`. The sixth gives the rule `format: "jpg"`, an option it does not know, to be
/// handed on to the translation: `#[validate(..)]` refuses an unknown option when it compiles (D4404).
#[tokio::test]
async fn validations__i18n_validation__test_validates_uniqueness_of_on_generated_message_name() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    NoOptions::new()
        .set(NoOptions::title, "unique!")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let generated = [
        NoOptions::generates(&tx, None).await,
        CustomMessage::generates(&tx, Some("custom")).await,
        IfCondition::generates(&tx, None).await,
        UnlessCondition::generates(&tx, None).await,
        OnCondition::generates(&tx, None).await,
    ];
    loco_orm_conformance::oracle::check_held("L54", &["assert"], generated.into_iter().all(|g| g));
}

/// `Topic.validates_associated :replies` over an invalid reply, for three of the six `COMMON_CASES`: no
/// options, `message: "custom"` and `on: [:create, :update]`. The rule is a call, so `if:` and `unless:` are the
/// Rust around it, and it takes no option it does not know (D4404). The error does not carry the `value:`, the
/// replies, that Rails hands to `generate_message`.
#[tokio::test]
async fn validations__i18n_validation__test_validates_associated_on_generated_message_name() {
    let _cx = Cx::new(&[]).await;
    let replies = [VaReply::new().set(VaReply::title, "reply")];
    let held = || VaTopic::replies.holding(&replies);
    let one = |valid: Result<(), ValidationErrors>, text: &str, given: bool| {
        let errors = valid.unwrap_err();
        let all: Vec<_> = errors.details_flagged().collect();
        matches!(all[..], [(name, kind, message, explicit)]
            if name == "replies" && *kind == ErrorKind::Invalid && message == text && explicit == given)
    };
    let topic = VaTopic::new();
    let plain = one(topic.validate_children(held()), "is invalid", false);
    let custom = topic.validate_children(held().message("custom"));
    let on_create = topic.validate_children(held().on(loco_orm::validate::Context::Create));
    let generated = plain && one(custom, "custom", true) && one(on_create, "is invalid", false);
    loco_orm_conformance::oracle::check_held("L64", &["assert"], generated);
}
