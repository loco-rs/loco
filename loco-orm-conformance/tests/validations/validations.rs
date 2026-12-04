//! `validations_test.rb`.
//!
//! `WrongReply.create!` is `WrongReply::new().create(&tx)`: a create whose
//! `#[validate]` rules fail answers `Error::Validation` and sends no statement.
//! `save(validate: false)` is `.skip_validation()` on the create shape.

use loco_orm_conformance::ar::WrongReply;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["topics", "developers"];

#[tokio::test]
async fn validations__test_invalid_record_exception() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `WrongReply.create!`, `WrongReply.new.save!`, and `r.save!` for a held `r`.
    check_err("L80", &WrongReply::new().create(&tx).await);
    check_err("L81", &WrongReply::new().create(&tx).await);
    let result = WrongReply::new().create(&tx).await;
    check_err("L84", &result);
    // L87 (`invalid.record == r`) compares the unsaved object; a failed create keeps
    // none (the shape is consumed), so the error carries the failures instead.
    assert!(matches!(result, Err(Error::Validation(ref e)) if !e.is_empty()));
}

#[tokio::test]
async fn validations__test_validate_with_bang() {
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
    // `validate!` raises `RecordInvalid`: `validate()` answers the failures as `Err`.
    let invalid = WrongReply::new().validate().map_err(Error::Validation);
    check_err("L91", &invalid);
}

#[tokio::test]
async fn validations__test_exception_on_create_bang_many() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let rows = [
        WrongReply::new().title("OK"),
        WrongReply::new().title("Wrong Create"),
    ];
    check_err("L105", &WrongReply::insert_many(rows).run(&tx).await);
}

#[tokio::test]
async fn validations__test_exception_on_create_bang_with_block() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // The block sets `content = nil`: the column stays unset.
    check_err("L111", &WrongReply::new().title("OK").create(&tx).await);
}

#[tokio::test]
async fn validations__test_exception_on_create_bang_many_with_block() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let rows = [
        WrongReply::new().title("OK"),
        WrongReply::new().title("Wrong Create"),
    ];
    check_err("L119", &WrongReply::insert_many(rows).run(&tx).await);
}

#[tokio::test]
async fn validations__test_save_without_validation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check("L128", &WrongReply::new().create(&tx).await.is_ok());
    check(
        "L129",
        &WrongReply::new().skip_validation().create(&tx).await.is_ok(),
    );
}
