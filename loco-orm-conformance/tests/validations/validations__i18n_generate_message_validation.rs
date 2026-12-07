//! `validations/i18n_generate_message_validation_test.rb`: the default messages (D68.18) are
//! `ErrorKind::message()`. Rails' translation lookup (`I18n.backend.store_translations`,
//! locale fallback, `%{value}` interpolation) is runtime YAML; those rows are `na(R17)`.

use loco_orm::error::{ErrorKind, ValidationErrors};
use loco_orm_conformance::ar::va::VaTopic;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn validations__i18n_generate_message_validation__test_generate_message_invalid_with_default_message(
) {
    let cx = Cx::new(&[]).await;
    let _tx = cx.tx().await;
    check("L29", &ErrorKind::Invalid.message());
}

#[tokio::test]
async fn validations__i18n_generate_message_validation__test_generate_message_taken_with_default_message(
) {
    let cx = Cx::new(&[]).await;
    let _tx = cx.tx().await;
    check("L38", &ErrorKind::Taken.message());
}

#[tokio::test]
async fn validations__i18n_generate_message_validation__test_RecordInvalid_exception_can_be_localized(
) {
    let cx = Cx::new(&[]).await;
    let _tx = cx.tx().await;
    let mut errors = ValidationErrors::new();
    errors.add_kind(VaTopic::title, ErrorKind::Invalid);
    errors.add_kind(VaTopic::title, ErrorKind::Blank);
    check("L51", &errors.record_invalid_message());
}
