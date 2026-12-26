//! `i18n_test.rb` (D575 re-triage of D255's `na(R14)`): Rails' `I18n.backend.store_translations`
//! is the typed catalog `Messages`, built explicitly. `Reply < Topic` (STI) is
//! `Messages::inherits`, which `human_attribute_name` and `model_name.human` consult for a
//! name the subclass has no entry for.
use loco_orm::messages::Messages;
use loco_orm_conformance::ar::va::{VaReply, VaTopic};
use loco_orm_conformance::prelude::*;

fn topic_names() -> Messages {
    Messages::new()
        .attribute_name(VaTopic::title, "topic title attribute")
        .model_name::<VaTopic>("topic model")
}

fn both_names() -> Messages {
    topic_names()
        .attribute_name(VaReply::title, "reply title attribute")
        .model_name::<VaReply>("reply model")
        .inherits::<VaReply, VaTopic>()
}

#[tokio::test]
async fn i18n__test_translated_model_attributes() {
    let _cx = Cx::new(&[]).await;
    check("L14", &topic_names().human_attribute_name(VaTopic::title));
}

#[tokio::test]
async fn i18n__test_translated_model_attributes_with_symbols() {
    let _cx = Cx::new(&[]).await;
    check("L19", &topic_names().human_attribute_name(VaTopic::title));
}

#[tokio::test]
async fn i18n__test_translated_model_attributes_with_sti() {
    let _cx = Cx::new(&[]).await;
    check("L24", &both_names().human_attribute_name(VaReply::title));
}

#[tokio::test]
async fn i18n__test_translated_model_attributes_with_sti_fallback() {
    let _cx = Cx::new(&[]).await;
    let names = topic_names().inherits::<VaReply, VaTopic>();
    check("L29", &names.human_attribute_name(VaReply::title));
}

#[tokio::test]
async fn i18n__test_translated_model_names() {
    let _cx = Cx::new(&[]).await;
    check("L34", &topic_names().human_model_name::<VaTopic>());
}

#[tokio::test]
async fn i18n__test_translated_model_names_with_sti() {
    let _cx = Cx::new(&[]).await;
    check("L39", &both_names().human_model_name::<VaReply>());
}

#[tokio::test]
async fn i18n__test_translated_model_names_with_sti_fallback() {
    let _cx = Cx::new(&[]).await;
    let names = topic_names().inherits::<VaReply, VaTopic>();
    check("L44", &names.human_model_name::<VaReply>());
}
