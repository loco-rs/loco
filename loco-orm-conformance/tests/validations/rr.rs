//! Unit RR (D219): the `alias_attribute` and virtual-attribute rows of the validation files.
//!
//! A validation rule is declared on a column, so `validates_uniqueness_of :new_title` over
//! `alias_attribute :new_title, :title` is the rule of the column the alias names
//! (`ar::assoc::v1`, guide §68). A virtual attribute (`attr_accessor`, `attribute :x, :decimal`
//! declared on a class at run time) has no counterpart: a model field is a column (GAPS-PP).
use loco_orm_conformance::ar::assoc::v1::{UniqReply, UniqTopic};
use loco_orm_conformance::models::Topic;
use loco_orm_conformance::oracle::{known_gap, Dialect as OracleDialect};
use loco_orm_conformance::prelude::*;

fn gap(slug: &str) -> bool {
    known_gap(OracleDialect::Sqlite, slug) || known_gap(OracleDialect::Postgres, slug)
}

const FIXTURES: &[&str] = &["topics", "warehouse-things"];

fn parent(topic: &Topic) -> i32 {
    i32::try_from(*topic.id.get()).unwrap_or_default()
}

#[tokio::test]
async fn validations__uniqueness_validation__test_validate_uniqueness_with_alias_attribute() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Topic.alias_attribute :new_title, :title; Topic.validates_uniqueness_of(:new_title)`
    let topic = UniqTopic::new().title("abc").validate_with(&tx).await;
    check("L124", &topic.is_ok());
}

#[tokio::test]
async fn validations__uniqueness_validation__test_validate_uniqueness_with_aliases() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Reply.validates_uniqueness_of(:new_content, scope: :new_parent_id)`
    let t = Topic::new().title("I'm unique!").create(&tx).await.unwrap();
    let r1 = UniqReply::new()
        .title("r1")
        .content("hello world")
        .parent_id(parent(&t))
        .create(&tx)
        .await;
    check("L190", &r1.is_ok());
    let r2 = UniqReply::new()
        .title("r2")
        .content("hello world")
        .parent_id(parent(&t))
        .create(&tx)
        .await;
    check("L193", &r2.is_err());
    // `r2.content = "something else"; r2.save`
    let r2_again = UniqReply::new()
        .title("r2")
        .content("something else")
        .parent_id(parent(&t))
        .create(&tx)
        .await;
    check("L196", &r2_again.is_ok());
    let t2 = Topic::new()
        .title("I'm unique too!")
        .create(&tx)
        .await
        .unwrap();
    let r3 = UniqReply::new()
        .title("r3")
        .content("hello world")
        .parent_id(parent(&t2))
        .create(&tx)
        .await;
    check("L200", &r3.is_ok());
}

#[tokio::test]
async fn validations__absence_validation__test_validates_absence_of_virtual_attribute_on_model() {
    if gap("virtual-attributes") {
        return;
    }
    unreachable!("known gap: virtual-attributes");
}

#[tokio::test]
async fn validations__length_validation__test_validates_length_of_virtual_attribute_on_model() {
    if gap("virtual-attributes") {
        return;
    }
    unreachable!("known gap: virtual-attributes");
}

#[tokio::test]
async fn validations__presence_validation__test_validates_presence_of_virtual_attribute_on_model() {
    if gap("virtual-attributes") {
        return;
    }
    unreachable!("known gap: virtual-attributes");
}

#[tokio::test]
async fn validations__numericality_validation__test_virtual_attribute() {
    if gap("virtual-attributes") {
        return;
    }
    unreachable!("known gap: virtual-attributes");
}

#[tokio::test]
async fn validations__numericality_validation__test_virtual_attribute_with_precision_and_scale() {
    if gap("virtual-attributes") {
        return;
    }
    unreachable!("known gap: virtual-attributes");
}

#[tokio::test]
async fn validations__numericality_validation__test_virtual_attribute_with_precision_round_down() {
    if gap("virtual-attributes") {
        return;
    }
    unreachable!("known gap: virtual-attributes");
}

#[tokio::test]
async fn validations__numericality_validation__test_virtual_attribute_with_precision_round_half_even(
) {
    if gap("virtual-attributes") {
        return;
    }
    unreachable!("known gap: virtual-attributes");
}

#[tokio::test]
async fn validations__numericality_validation__test_virtual_attribute_with_precision_round_up() {
    if gap("virtual-attributes") {
        return;
    }
    unreachable!("known gap: virtual-attributes");
}

#[tokio::test]
async fn validations__numericality_validation__test_virtual_attribute_with_scale() {
    if gap("virtual-attributes") {
        return;
    }
    unreachable!("known gap: virtual-attributes");
}

#[tokio::test]
async fn validations__numericality_validation__test_virtual_attribute_without_precision() {
    if gap("virtual-attributes") {
        return;
    }
    unreachable!("known gap: virtual-attributes");
}

#[tokio::test]
async fn validations__test_validates_acceptance_of_as_database_column() {
    if gap("virtual-attributes") {
        return;
    }
    unreachable!("known gap: virtual-attributes");
}

#[tokio::test]
async fn validations__test_acceptance_validator_doesnt_require_db_connection() {
    if gap("virtual-attributes") {
        return;
    }
    unreachable!("known gap: virtual-attributes");
}
