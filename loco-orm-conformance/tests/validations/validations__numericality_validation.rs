//! `validations/numericality_validation_test.rb`.

use loco_orm_conformance::ar::*;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &[];

#[tokio::test]
async fn validations__numericality_validation__test_on_abstract_class() {
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
    // `numericality: { equal_to: 10_000_000.12 }` over the typed decimal is the `range` bound.
    let subject = BalancedNumeric::new().bank_balance(Decimal::new(1_000_000_012, 2));
    check("L81", &subject.validate().is_ok());
}
