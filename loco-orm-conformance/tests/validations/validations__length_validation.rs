//! `validations/length_validation_test.rb`: `validates_size_of :pets` is `size(min, max)` on the
//! `has_many` (`ar::va`), checked by `owner.validate_children(Owner::pets.holding(&pets))` over the
//! built pets the owner would be saved with, and by `save` of the graph that holds them. Rails'
//! `refute o.save` records the value of `o.save` (false), so `is_ok()` is checked;
//! `errors[:pets].any?` is `any(..)` over the errors that `save` answers.

use loco_orm_conformance::ar::va::*;
use loco_orm_conformance::oracle::{check_holds, known_gap, Dialect};
use loco_orm_conformance::prelude::*;

type Outcome = Result<(), loco_orm::error::ValidationErrors>;

/// The validation errors a save answered; another failure is the test's own.
fn outcome<M>(saved: loco_orm::Result<M>) -> Outcome {
    match saved {
        Ok(_) => Ok(()),
        Err(Error::Validation(errors)) => Err(errors),
        Err(other) => panic!("not a validation failure: {other}"),
    }
}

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
    // A save does not judge `size(min = ..)` when no child is attached: the owner is written.
    if known_gap(Dialect::Sqlite, "size-minimum-on-save")
        || known_gap(Dialect::Postgres, "size-minimum-on-save")
    {
        return;
    }
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `validates_size_of` is an attribute of the model, which compiled.
    check_holds("L18", true);
    // `validates_size_of :pets, minimum: 1` on `Owner.new("name" => "nopets")`.
    let owner = || VaOwner::new().set(VaOwner::name, "nopets");
    let apet = [VaPet::new().set(VaPet::name, "apet")];
    let o = outcome(Graph::create(owner()).save().on(&tx).await);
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
    // A save does not judge `size(min = ..)` when no child is attached: the owner is written.
    if known_gap(Dialect::Sqlite, "size-minimum-on-save")
        || known_gap(Dialect::Postgres, "size-minimum-on-save")
    {
        return;
    }
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    check_holds("L27", true);
    // `within: 1..2`.
    let owner = || VaOwnerWithin::new().set(VaOwnerWithin::name, "nopets");
    let pet = || VaPet::new().set(VaPet::name, "apet");
    let none = outcome(Graph::create(owner()).save().on(&tx).await);
    check("L29", &none.is_ok());
    check("L30", &any_within(&none));
    check(
        "L33",
        &owner()
            .validate_children(VaOwnerWithin::pets.holding(&[pet()]))
            .is_ok(),
    );
    let three = outcome(
        Graph::create(owner())
            .has_many(VaOwnerWithin::pets, pet())
            .has_many(VaOwnerWithin::pets, pet())
            .has_many(VaOwnerWithin::pets, pet())
            .save()
            .on(&tx)
            .await,
    );
    check("L36", &three.is_ok());
    check("L37", &any_within(&three));
}

#[tokio::test]
async fn validations__length_validation__test_validates_size_of_association_utf8() {
    // A save does not judge `size(min = ..)` when no child is attached: the owner is written.
    if known_gap(Dialect::Sqlite, "size-minimum-on-save")
        || known_gap(Dialect::Postgres, "size-minimum-on-save")
    {
        return;
    }
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let owner = || VaOwner::new().set(VaOwner::name, "あいうえおかきくけこ");
    let pets = [VaPet::new().set(VaPet::name, "あいうえおかきくけこ")];
    let none = outcome(Graph::create(owner()).save().on(&tx).await);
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
    // A save does not judge `size(min = ..)` when no child is attached: the owner is written.
    if known_gap(Dialect::Sqlite, "size-minimum-on-save")
        || known_gap(Dialect::Postgres, "size-minimum-on-save")
    {
        return;
    }
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `validates_size_of :pets, minimum: 1`; `@owner.new` with no pet cannot be saved.
    let bare = outcome(Graph::create(VaOwner::new()).save().on(&tx).await);
    check("L52", &bare.is_ok());
    check("L53", &any(&bare));
    // `owner.pets.build`: valid, and it saves.
    let with_pet = || Graph::create(VaOwner::new()).has_many(VaOwner::pets, VaPet::new());
    check("L55", &with_pet().validate().is_ok());
    let saved = with_pet().save().on(&tx).await;
    check("L56", &saved.is_ok());
    let owner = saved.unwrap();
    let pet = VaPet::query().first().on(&tx).await.unwrap().unwrap();
    // `owner.update pets_attributes: [{ _destroy: 1, id: pet.id }]`: the only pet is marked for
    // destruction, so it no longer counts towards the minimum.
    let destroy = || Graph::of(&owner).has_many(VaOwner::pets, Destroy(pet.clone()));
    check("L59", &destroy().save().on(&tx).await.is_ok());
    check("L60", &destroy().validate().is_err());
    check("L61", &any(&destroy().validate()));
    let n = VaPet::query().count().on(&tx).await.unwrap();
    check("L62", &n);
}
