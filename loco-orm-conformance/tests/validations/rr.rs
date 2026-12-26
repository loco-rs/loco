//! Unit RR (D219): the `alias_attribute` and virtual-attribute rows of the validation files.
//!
//! A validation rule is declared on a column, so `validates_uniqueness_of :new_title` over
//! `alias_attribute :new_title, :title` is the rule of the column the alias names
//! (`ar::assoc::v1`, guide §68). A virtual attribute (`attr_accessor`, `attribute :x, :decimal`
//! declared on a class at run time) has no counterpart: a model field is a column (GAPS-PP).
use loco_orm::validate::DecimalInput;
use loco_orm_conformance::ar::assoc::v1::{RepliedTopic, UniqAliasedTopic, UniqReplyAliased};
use loco_orm_conformance::ar::rr::{
    RrAbsentInterest, RrAcceptedTopic, RrPresentInterest, RrVirtualPet,
};
use loco_orm_conformance::ar::vi::{
    ViNoPrecision, ViPrecision4Scale2, ViPrecision5, ViScale2, ViVirtual,
};
use loco_orm_conformance::oracle::Dialect as OracleDialect;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["topics", "warehouse-things"];

#[tokio::test]
async fn validations__uniqueness_validation__test_validate_uniqueness_with_alias_attribute() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Topic.alias_attribute :new_title, :title; Topic.validates_uniqueness_of(:new_title)`
    let topic = UniqAliasedTopic::new()
        .set(UniqAliasedTopic::new_title, "abc")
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
    let topic = |title: &str| {
        let topic = RepliedTopic::new().set(RepliedTopic::title, title);
        topic.create().on(&tx)
    };
    let reply = |title: &str, content: &str| {
        let reply = UniqReplyAliased::new().set(UniqReplyAliased::title, title);
        reply.set(UniqReplyAliased::content, content)
    };
    let t = topic("I'm unique!").await.unwrap();
    let replies = t.assoc(RepliedTopic::aliased_replies);
    let r1 = replies.create(reply("r1", "hello world")).on(&tx).await;
    check("L190", &r1.unwrap().valid().on(&tx).await.is_ok());
    let r2 = replies.create(reply("r2", "hello world")).on(&tx).await;
    check("L193", &r2.is_err());
    // `r2.content = "something else"; r2.save`
    let r2 = replies.create(reply("r2", "something else")).on(&tx).await;
    check("L196", &r2.is_ok());
    let t2 = topic("I'm unique too!").await.unwrap();
    let r3 = t2.assoc(RepliedTopic::aliased_replies);
    let r3 = r3.create(reply("r3", "hello world")).on(&tx).await;
    check("L200", &r3.unwrap().valid().on(&tx).await.is_ok());
}

#[tokio::test]
async fn validations__numericality_validation__test_virtual_attribute() {
    if known_gap(OracleDialect::Sqlite, "numericality-decimal-digits")
        || known_gap(OracleDialect::Postgres, "numericality-decimal-digits")
    {
        return;
    }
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
    if known_gap(OracleDialect::Sqlite, "virtual-attributes")
        || known_gap(OracleDialect::Postgres, "virtual-attributes")
    {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Pet.create!(name: "Fancy Pants", nickname: "Fancy")`
    let pet = RrVirtualPet::new()
        .set(RrVirtualPet::name, "Fancy Pants")
        .set(RrVirtualPet::nickname, "Fancy")
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L73", &pet.valid().on(&tx).await.is_ok());
    let pet = pet.change().set(RrVirtualPet::nickname, "");
    check("L77", &pet.validate().is_err());
}

#[tokio::test]
async fn validations__presence_validation__test_validates_presence_of_virtual_attribute_on_model() {
    if known_gap(OracleDialect::Sqlite, "virtual-attributes")
        || known_gap(OracleDialect::Postgres, "virtual-attributes")
    {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let interest = RrPresentInterest::new()
        .set(RrPresentInterest::topic, "Thought Leadering")
        .set(RrPresentInterest::abbreviation, "tl")
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L77", &interest.valid().on(&tx).await.is_ok());
    let interest = interest.change().set(RrPresentInterest::abbreviation, "");
    check("L81", &interest.validate().is_err());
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
    check("L68", &interest.change().validate().is_ok());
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
