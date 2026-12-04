//! `validations/presence_validation_test.rb`.

use loco_orm_conformance::ar::*;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["humans"];

#[tokio::test]
async fn validations__presence_validation__test_validates_presence_of_non_association() {
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
    // `Boy.validates_presence_of(:name)`: invalid without a name, valid once it is set.
    check("L18", &PresentNameHuman::new().validate().is_err());
    check("L21", &PresentNameHuman::new().name("Alex").validate().is_ok());
}
