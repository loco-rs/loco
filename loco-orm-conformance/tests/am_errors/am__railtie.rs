//! `activemodel/test/cases/railtie_test.rb`: 5 manifest rows.
//!
//! `config.active_model.i18n_customize_full_message` is a switch of the message catalog.

use loco_orm::messages::Messages;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn am__railtie__test_i18n_customize_full_message_defaults_to_false() {
    let _cx = Cx::active_model().await;
    check("L39", &Messages::new().customizes_full_message());
}

#[tokio::test]
async fn am__railtie__test_i18n_customize_full_message_can_be_disabled() {
    let _cx = Cx::active_model().await;
    // Rails' `= false` is not turning it on: a catalog has no other way to be off.
    check("L46", &Messages::new().customizes_full_message());
}

#[tokio::test]
async fn am__railtie__test_i18n_customize_full_message_can_be_enabled() {
    let _cx = Cx::active_model().await;
    check(
        "L53",
        &Messages::new()
            .customize_full_message()
            .customizes_full_message(),
    );
}
