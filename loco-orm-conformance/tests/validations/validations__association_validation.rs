//! `validations/association_validation_test.rb`.

use loco_orm_conformance::ar::*;
use loco_orm_conformance::models::Human;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["humans", "interests"];

#[tokio::test]
async fn validations__association_validation__test_validates_presence_of_belongs_to_association_existing_parent(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `human.interests.build(topic: "Airplanes")` carries the parent's key; the belongs_to
    // is present when its key is.
    let human = Human::new().name("John").create(&tx).await.unwrap();
    let interest = HumanInterest::new()
        .topic("Airplanes")
        .human_id(*human.id.get() as i32);
    check("L96", &interest.validate().is_ok());
}
