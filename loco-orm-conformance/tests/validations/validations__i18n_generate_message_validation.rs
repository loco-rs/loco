//! `validations/i18n_generate_message_validation_test.rb`: the default messages (D68.18) are
//! `ErrorKind::message()`. Rails' translation lookup (`I18n.backend.store_translations`,
//! is `loco_orm::messages::Messages`, a typed catalog passed explicitly, and `loco_orm::locale::Locales` holds
//! one for each locale.

use loco_orm::error::{ErrorKind, ValidationErrors};
use loco_orm::locale::{with_locale_sync, Locales};
use loco_orm::messages::Messages;
use loco_orm_conformance::ar::va::VaTopic;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn validations__i18n_generate_message_validation__test_generate_message_invalid_with_default_message(
) {
    let _cx = Cx::new(&[]).await;
    check(
        "L29",
        &Messages::new().generate_message(VaTopic::title, &ErrorKind::Invalid, None, Some("title")),
    );
}

#[tokio::test]
async fn validations__i18n_generate_message_validation__test_generate_message_taken_with_default_message(
) {
    let _cx = Cx::new(&[]).await;
    check(
        "L38",
        &Messages::new().generate_message(VaTopic::title, &ErrorKind::Taken, None, Some("title")),
    );
}

#[tokio::test]
async fn validations__i18n_generate_message_validation__test_recordinvalid_exception_can_be_localized(
) {
    let _cx = Cx::new(&[]).await;
    let mut errors = ValidationErrors::new();
    errors.add_kind(VaTopic::title, ErrorKind::Invalid);
    errors.add_kind(VaTopic::title, ErrorKind::Blank);
    check("L51", &errors.record_invalid_message());
}

#[tokio::test]
async fn validations__i18n_generate_message_validation__test_generate_message_invalid_with_custom_message(
) {
    let _cx = Cx::new(&[]).await;
    let m = Messages::new();
    check(
        "L33",
        &m.generate_message(
            VaTopic::title,
            &ErrorKind::Invalid,
            Some("custom message %{value}"),
            Some("title"),
        ),
    );
}

#[tokio::test]
async fn validations__i18n_generate_message_validation__test_generate_message_taken_with_custom_message(
) {
    let _cx = Cx::new(&[]).await;
    let m = Messages::new();
    check(
        "L42",
        &m.generate_message(
            VaTopic::title,
            &ErrorKind::Taken,
            Some("custom message %{value}"),
            Some("title"),
        ),
    );
}

#[tokio::test]
async fn validations__i18n_generate_message_validation__test_recordinvalid_exception_translation_falls_back_to_the_errors_namespace(
) {
    let _cx = Cx::new(&[]).await;
    let mut errors = ValidationErrors::new();
    errors.add_kind(VaTopic::title, ErrorKind::Blank);
    let m = Messages::new().record_invalid("fallback message");
    check("L59", &m.record_invalid_message(&errors));
}

#[tokio::test]
async fn validations__i18n_generate_message_validation__test_translation_for_taken_can_be_overridden(
) {
    let _cx = Cx::new(&[]).await;
    let text = "Custom taken message";
    let m = Messages::new().global_attribute_message(VaTopic::title, &ErrorKind::Taken, text);
    check(
        "L66",
        &m.generate_message(VaTopic::title, &ErrorKind::Taken, None, Some("title")),
    );
}

#[tokio::test]
async fn validations__i18n_generate_message_validation__test_translation_for_taken_can_be_overridden_in_activerecord_scope(
) {
    let _cx = Cx::new(&[]).await;
    let m = Messages::new().message(&ErrorKind::Taken, "Custom taken message");
    check(
        "L73",
        &m.generate_message(VaTopic::title, &ErrorKind::Taken, None, Some("title")),
    );
}

#[tokio::test]
async fn validations__i18n_generate_message_validation__test_translation_for_taken_can_be_overridden_in_activerecord_model_scope(
) {
    let _cx = Cx::new(&[]).await;
    let m = Messages::new().model_message::<VaTopic>(&ErrorKind::Taken, "Custom taken message");
    check(
        "L80",
        &m.generate_message(VaTopic::title, &ErrorKind::Taken, None, Some("title")),
    );
}

#[tokio::test]
async fn validations__i18n_generate_message_validation__test_translation_for_taken_can_be_overridden_in_activerecord_attributes_scope(
) {
    let _cx = Cx::new(&[]).await;
    let m = Messages::new().attribute_message(
        VaTopic::title,
        &ErrorKind::Taken,
        "Custom taken message",
    );
    check(
        "L87",
        &m.generate_message(VaTopic::title, &ErrorKind::Taken, None, Some("title")),
    );
}

#[tokio::test]
async fn validations__i18n_generate_message_validation__test_activerecord_attributes_scope_falls_back_to_parent_locale_before_it_falls_back_to_the_errors_namespace(
) {
    let _cx = Cx::new(&[]).await;
    // `store_translations "en", ..title.taken` and `"en-US", errors.messages.taken`: `en-US` asks its parent
    // for the attribute scope before it falls back to its own `errors` namespace. `generate_message(:heading, ..)`
    // is a column of the model here.
    let en =
        Messages::new().attribute_message(VaTopic::title, &ErrorKind::Taken, "custom en message");
    let en_us = Messages::new().default_message(&ErrorKind::Taken, "generic en-US fallback");
    let locales = Locales::new()
        .locale("en", en)
        .locale("en-US", en_us)
        .fallback("en-US", "en");
    let en_us = with_locale_sync("en-US", || locales.current_messages()).unwrap();
    check(
        "L97",
        &en_us.generate_message(VaTopic::title, &ErrorKind::Taken, None, Some("title")),
    );
    check(
        "L98",
        &en_us.generate_message(VaTopic::content, &ErrorKind::Taken, None, Some("heading")),
    );
}
