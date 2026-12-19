//! `validations/absence_validation_test.rb`.

use loco_orm_conformance::ar::*;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["humans"];

#[tokio::test]
async fn validations__absence_validation__test_non_association() {
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
    // `validates_absence_of :name`: a new human without a name is valid, with one it is not.
    check("L16", &AbsentNameHuman::new().validate().is_ok());
    check(
        "L17",
        &AbsentNameHuman::new()
            .set(AbsentNameHuman::name, "Alex")
            .validate()
            .is_err(),
    );
}
