//! `validations/length_validation_test.rb`: `validates_size_of :pets` is `size(min, max)` on the
//! `has_many` (`ar::va`), checked by `owner.validate_children(Owner::pets.holding(&pets))` over the
//! built pets the owner would be saved with. Rails' `refute o.save` records the value of `o.save`
//! (false), so `is_ok()` is checked; `errors[:pets].any?` is `any(..)`.

use loco_orm_conformance::ar::va::*;
use loco_orm_conformance::prelude::*;

fn gap(slug: &str) -> bool {
    loco_orm_conformance::oracle::known_gap(loco_orm_conformance::oracle::Dialect::Sqlite, slug)
        || loco_orm_conformance::oracle::known_gap(
            loco_orm_conformance::oracle::Dialect::Postgres,
            slug,
        )
}

type Outcome = Result<(), loco_orm::error::ValidationErrors>;

fn any(outcome: &Outcome) -> bool {
    outcome
        .as_ref()
        .err()
        .is_some_and(|e| e.on_relation(VaOwner::pets).next().is_some())
}

fn any_within(outcome: &Outcome) -> bool {
    outcome
        .as_ref()
        .err()
        .is_some_and(|e| e.on_relation(VaOwnerWithin::pets).next().is_some())
}

#[tokio::test]
async fn validations__length_validation__test_validates_size_of_association() {
    let _cx = Cx::new(&[]).await;
    // `validates_size_of :pets, minimum: 1` on `Owner.new("name" => "nopets")`.
    let owner = || VaOwner::new().name("nopets");
    let apet = [VaPet::new().name("apet")];
    let o = owner().validate_children(VaOwner::pets.holding(&apet[..0]));
    check("L20", &o.is_ok());
    check("L21", &any(&o));
    // `o.pets.build("name" => "apet")`.
    check(
        "L23",
        &owner()
            .validate_children(VaOwner::pets.holding(&apet))
            .is_ok(),
    );
}

#[tokio::test]
async fn validations__length_validation__test_validates_size_of_association_using_within() {
    let _cx = Cx::new(&[]).await;
    // `within: 1..2`.
    let owner = || VaOwnerWithin::new().name("nopets");
    let pets = [
        VaPet::new().name("apet"),
        VaPet::new().name("apet"),
        VaPet::new().name("apet"),
    ];
    let none = owner().validate_children(VaOwnerWithin::pets.holding(&pets[..0]));
    check("L29", &none.is_ok());
    check("L30", &any_within(&none));
    check(
        "L33",
        &owner()
            .validate_children(VaOwnerWithin::pets.holding(&pets[..1]))
            .is_ok(),
    );
    let three = owner().validate_children(VaOwnerWithin::pets.holding(&pets));
    check("L36", &three.is_ok());
    check("L37", &any_within(&three));
}

#[tokio::test]
async fn validations__length_validation__test_validates_size_of_association_utf8() {
    let _cx = Cx::new(&[]).await;
    let owner = || VaOwner::new().name("あいうえおかきくけこ");
    let pets = [VaPet::new().name("あいうえおかきくけこ")];
    let none = owner().validate_children(VaOwner::pets.holding(&pets[..0]));
    check("L43", &none.is_ok());
    check("L44", &any(&none));
    check(
        "L46",
        &owner()
            .validate_children(VaOwner::pets.holding(&pets))
            .is_ok(),
    );
}

#[tokio::test]
async fn validations__length_validation__test_validates_size_of_respects_records_marked_for_destruction(
) {
    // Rails L49
    if gap("marked-for-destruction-flag") {
        return;
    }
    unreachable!("known gap: marked-for-destruction-flag");
}
