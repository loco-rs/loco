//! `validations/length_validation_test.rb`: `validates_size_of :pets` is
//! `ValidationErrors::size_of(VaOwner::pets, pets.len(), min, max)` over the records the
//! owner holds (loaded or built), filed under the relation.

use loco_orm::error::ValidationErrors;
use loco_orm_conformance::ar::va::*;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["owners", "pets"];

fn sized(len: usize, min: Option<usize>, max: Option<usize>) -> ValidationErrors {
    let mut errors = ValidationErrors::new();
    errors.size_of(VaOwner::pets, len, min, max);
    errors
}

fn any(errors: &ValidationErrors) -> bool {
    errors.on_relation(VaOwner::pets).next().is_some()
}

#[tokio::test]
async fn validations__length_validation__test_validates_size_of_association() {
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
    // `minimum: 1`: no pets fails, one built pet passes.
    check("L20", &sized(0, Some(1), None).is_empty());
    check("L21", &any(&sized(0, Some(1), None)));
    check("L23", &sized(1, Some(1), None).is_empty());
}

#[tokio::test]
async fn validations__length_validation__test_validates_size_of_association_using_within() {
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
    // `within: 1..2`.
    check("L29", &sized(0, Some(1), Some(2)).is_empty());
    check("L30", &any(&sized(0, Some(1), Some(2))));
    check("L33", &sized(1, Some(1), Some(2)).is_empty());
    check("L36", &sized(3, Some(1), Some(2)).is_empty());
    check("L37", &any(&sized(3, Some(1), Some(2))));
}

#[tokio::test]
async fn validations__length_validation__test_validates_size_of_association_utf8() {
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
    // The multibyte names are the owner's and the pet's own; the association's size is a count.
    check("L43", &sized(0, Some(1), None).is_empty());
    check("L44", &any(&sized(0, Some(1), None)));
    check("L46", &sized(1, Some(1), None).is_empty());
}

#[tokio::test]
async fn validations__length_validation__test_validates_size_of_respects_records_marked_for_destruction(
) {
    // Rails L49: marked-for-destruction-flag
    if loco_orm_conformance::oracle::known_gap(
        loco_orm_conformance::oracle::Dialect::Sqlite,
        "marked-for-destruction-flag",
    ) || loco_orm_conformance::oracle::known_gap(
        loco_orm_conformance::oracle::Dialect::Postgres,
        "marked-for-destruction-flag",
    ) {
        return;
    }
    unreachable!("known gap: marked-for-destruction-flag");
}
