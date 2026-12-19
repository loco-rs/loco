//! Unit RR (D219): the `alias_attribute` and virtual-attribute rows of the validation files.
//!
//! A validation rule is declared on a column, so `validates_uniqueness_of :new_title` over
//! `alias_attribute :new_title, :title` is the rule of the column the alias names
//! (`ar::assoc::v1`, guide §68). A virtual attribute (`attr_accessor`, `attribute :x, :decimal`
//! declared on a class at run time) has no counterpart: a model field is a column (GAPS-PP).
use loco_orm::validate::DecimalInput;
use loco_orm_conformance::ar::assoc::v1::{UniqReply, UniqTopic};
use loco_orm_conformance::ar::rr::{
    RrAbsentInterest, RrAcceptedTopic, RrPresentInterest, RrVirtualPet,
};
use loco_orm_conformance::ar::vi::{
    ViNoPrecision, ViPrecision4Scale2, ViPrecision5, ViScale2, ViVirtual,
};
use loco_orm_conformance::models::Topic;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["topics", "warehouse-things"];

fn parent(topic: &Topic) -> i32 {
    i32::try_from(*topic.id.get()).unwrap_or_default()
}

#[tokio::test]
async fn validations__uniqueness_validation__test_validate_uniqueness_with_alias_attribute() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Topic.alias_attribute :new_title, :title; Topic.validates_uniqueness_of(:new_title)`
    let topic = UniqTopic::new()
        .set(UniqTopic::title, "abc")
        .validate_with()
        .on(&tx)
        .await;
    check("L124", &topic.is_ok());
}

#[tokio::test]
async fn validations__uniqueness_validation__test_validate_uniqueness_with_aliases() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Reply.validates_uniqueness_of(:new_content, scope: :new_parent_id)`
    let t = Topic::new()
        .set(Topic::title, "I'm unique!")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let r1 = UniqReply::new()
        .set(UniqReply::title, "r1")
        .set(UniqReply::content, "hello world")
        .set(UniqReply::parent_id, parent(&t))
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `assert_predicate r1, :valid?`
    check("L190", &r1.valid_without_queries().is_ok());
    let r2 = UniqReply::new()
        .set(UniqReply::title, "r2")
        .set(UniqReply::content, "hello world")
        .set(UniqReply::parent_id, parent(&t))
        .create()
        .on(&tx)
        .await;
    check("L193", &r2.is_err());
    // `r2.content = "something else"; r2.save`
    let r2_again = UniqReply::new()
        .set(UniqReply::title, "r2")
        .set(UniqReply::content, "something else")
        .set(UniqReply::parent_id, parent(&t))
        .create()
        .on(&tx)
        .await;
    check("L196", &r2_again.is_ok());
    let t2 = Topic::new()
        .set(Topic::title, "I'm unique too!")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let r3 = UniqReply::new()
        .set(UniqReply::title, "r3")
        .set(UniqReply::content, "hello world")
        .set(UniqReply::parent_id, parent(&t2))
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L200", &r3.valid_without_queries().is_ok());
}

#[tokio::test]
async fn validations__numericality_validation__test_virtual_attribute() {
    let _cx = Cx::new(&[]).await;
    // `virtual_decimal_number: 1_000_000_000.1234545` against `equal_to: 1_000_000_000.123454`
    let subject = ViVirtual::new().set(
        ViVirtual::virtual_decimal_number,
        loco_orm::validate::DecimalInput::from(1_000_000_000.123_454_5_f64),
    );
    check("L61", &subject.validate().is_ok());
}

#[tokio::test]
async fn validations__numericality_validation__test_virtual_attribute_with_precision_and_scale() {
    let _cx = Cx::new(&[]).await;
    for raw in [
        DecimalInput::from("99.994"),
        DecimalInput::from(99.994_f64),
        DecimalInput::from(Decimal::new(99_994, 3)),
    ] {
        let subject = ViPrecision4Scale2::new().set(
            ViPrecision4Scale2::virtual_decimal_number,
            loco_orm::validate::DecimalInput::from(raw),
        );
        check(
            "L149",
            &subject
                .attribute(ViPrecision4Scale2::virtual_decimal_number)
                .unwrap(),
        );
        check("L150", &subject.validate().is_ok());
    }
    for raw in [
        DecimalInput::from("99.999"),
        DecimalInput::from(99.999_f64),
        DecimalInput::from(Decimal::new(99_999, 3)),
    ] {
        let subject = ViPrecision4Scale2::new().set(
            ViPrecision4Scale2::virtual_decimal_number,
            loco_orm::validate::DecimalInput::from(raw),
        );
        check(
            "L155",
            &subject
                .attribute(ViPrecision4Scale2::virtual_decimal_number)
                .unwrap(),
        );
        check("L156", &subject.validate().is_err());
    }
}

#[tokio::test]
async fn validations__numericality_validation__test_virtual_attribute_with_precision_round_down() {
    let _cx = Cx::new(&[]).await;
    let subject = ViPrecision5::new().set(
        ViPrecision5::virtual_decimal_number,
        loco_orm::validate::DecimalInput::from(123.454_f64),
    );
    check("L103", &subject.validate().is_ok());
}

#[tokio::test]
async fn validations__numericality_validation__test_virtual_attribute_with_precision_round_half_even(
) {
    let _cx = Cx::new(&[]).await;
    let subject = ViPrecision5::new().set(
        ViPrecision5::virtual_decimal_number,
        loco_orm::validate::DecimalInput::from(123.455_f64),
    );
    check("L116", &subject.validate().is_err());
}

#[tokio::test]
async fn validations__numericality_validation__test_virtual_attribute_with_precision_round_up() {
    let _cx = Cx::new(&[]).await;
    let subject = ViPrecision5::new().set(
        ViPrecision5::virtual_decimal_number,
        loco_orm::validate::DecimalInput::from(123.456_f64),
    );
    check("L127", &subject.validate().is_err());
}

#[tokio::test]
async fn validations__numericality_validation__test_virtual_attribute_with_scale() {
    let _cx = Cx::new(&[]).await;
    let subject = ViScale2::new().set(
        ViScale2::virtual_decimal_number,
        loco_orm::validate::DecimalInput::from(1.001_f64),
    );
    check("L138", &subject.validate().is_err());
}

#[tokio::test]
async fn validations__numericality_validation__test_virtual_attribute_without_precision() {
    let _cx = Cx::new(&[]).await;
    let subject = ViNoPrecision::new().set(
        ViNoPrecision::virtual_decimal_number,
        loco_orm::validate::DecimalInput::from(65.6_f64),
    );
    check("L92", &subject.validate().is_ok());
}

#[tokio::test]
async fn validations__length_validation__test_validates_length_of_virtual_attribute_on_model() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Pet.create!(name: "Fancy Pants", nickname: "Fancy")`; `pet.valid?`
    let pet = RrVirtualPet::new()
        .set(RrVirtualPet::name, "Fancy Pants")
        .set(RrVirtualPet::nickname, "Fancy")
        .create()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L73",
        &pet.clone()
            .change()
            .set(RrVirtualPet::nickname, "Fancy")
            .validate()
            .is_ok(),
    );
    // `pet.nickname = ""`
    check(
        "L77",
        &pet.change()
            .set(RrVirtualPet::nickname, "")
            .validate()
            .is_err(),
    );
}

#[tokio::test]
async fn validations__presence_validation__test_validates_presence_of_virtual_attribute_on_model() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let interest = RrPresentInterest::new()
        .set(RrPresentInterest::topic, "Thought Leadering")
        .set(RrPresentInterest::abbreviation, "tl")
        .create()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L77",
        &interest
            .clone()
            .change()
            .set(RrPresentInterest::abbreviation, "tl")
            .validate()
            .is_ok(),
    );
    check(
        "L81",
        &interest
            .change()
            .set(RrPresentInterest::abbreviation, "")
            .validate()
            .is_err(),
    );
}

#[tokio::test]
async fn validations__absence_validation__test_validates_absence_of_virtual_attribute_on_model() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let interest = RrAbsentInterest::new()
        .set(RrAbsentInterest::topic, "Thought Leadering")
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L68", &interest.clone().change().validate().is_ok());
    // `interest.token = "tl"`
    check(
        "L72",
        &interest
            .change()
            .set(RrAbsentInterest::token, "tl")
            .validate()
            .is_err(),
    );
}

#[tokio::test]
async fn validations__test_validates_acceptance_of_as_database_column() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `klass.create("approved" => true)`
    let topic = RrAcceptedTopic::new()
        .set(RrAcceptedTopic::approved, true)
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L159", &topic.approved);
}
