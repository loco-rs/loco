//! `validations/presence_validation_test.rb`.

use loco_orm_conformance::ar::assoc::v1::{ContextInterest, ContextInterestContext};
use loco_orm_conformance::ar::*;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["humans"];

#[tokio::test]
async fn validations__presence_validation__test_validates_presence_of_non_association() {
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
    // `Boy.validates_presence_of(:name)`: invalid without a name, valid once it is set.
    check("L18", &PresentNameHuman::new().validate().is_err());
    check(
        "L21",
        &PresentNameHuman::new()
            .set(PresentNameHuman::name, "Alex")
            .validate()
            .is_ok(),
    );
}

#[tokio::test]
async fn validations__presence_validation__test_validates_presence_with_on_context() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Interest.validates_presence_of(:topic, on: :required_name)`: `save!` passes, and
    // `valid?(:required_name)` does not.
    let (valid, _sql) = Box::pin(capture(async {
        ContextInterest::new().insert().on(&tx).await.unwrap();
        ContextInterest::new()
            .context(ContextInterestContext::RequiredName)
            .validate()
            .is_ok()
    }))
    .await;
    check("L102", &valid);
}

#[tokio::test]
async fn validations__presence_validation__test_validations_run_on_persisted_record() {
    use loco_orm_conformance::ar::va::{VaInterest, VaInterestRequired};
    let cx = Cx::new(&["interests"]).await;
    let tx = cx.tx().await;
    // `Interest.new.save!` with no rule, then `validates_presence_of(:topic)` is added: the same
    // stored row is now invalid (`valid?` checks every column of a persisted record).
    let saved = VaInterest::new().create().on(&tx).await.unwrap();
    let plain = VaInterestRequired::find(Id::<VaInterestRequired>::new(*saved.id.get()))
        .on(&tx)
        .await
        .unwrap();
    // The first `valid?` is the model before the rule: a changeset over the stored row with
    // nothing set passes.
    check("L89", &saved.change().validate().is_ok());
    check("L93", &plain.valid_without_queries().is_err());
}
