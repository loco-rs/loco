//! `reload_models_test.rb` `has_one_with_reload` (D3615). Rails reloads the `Owner` class between
//! two assignments (`remove_const` + `load`, a development-mode reload); a Rust model is not
//! reloaded at run time, so that step has no counterpart. What the row observes after it is
//! ported: a pet assigned an owner reads back that owner.
use loco_orm::{ByKey, Model as _};
use loco_orm_conformance::ar::assoc::t1::hmt::{Owner, Pet};
use loco_orm_conformance::oracle::check_passes;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn reload_models__test_has_one_with_reload() {
    let cx = Cx::new(&["pets", "owners"]).await;
    let tx = cx.tx().await;
    let find_pet = || Pet::filter(Pet::name.eq("parrot")).take().on(&tx);
    let find_owner = || Owner::filter(Owner::name.eq("ashley")).take().on(&tx);
    // `pet.owner = Owner.find_by_name("ashley")`, twice (the second after Rails' class reload).
    for _ in 0..2 {
        let pet = find_pet().await.unwrap().unwrap();
        let owner = find_owner().await.unwrap().unwrap();
        pet.assoc(Pet::owner).set(&owner).on(&tx).await.unwrap();
    }
    let pet = find_pet().await.unwrap().unwrap();
    let read = pet
        .related(Pet::owner)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let ashley = find_owner().await.unwrap().unwrap();
    // `assert_equal pet.owner, Owner.find_by_name("ashley")`: Rails' record `==` (by key); the
    // recorded record carries a volatile `updated_at`.
    check_passes(
        "L25",
        ByKey(read.clone()) == ByKey(ashley) && read.name.as_deref() == Some("ashley"),
    );
}
