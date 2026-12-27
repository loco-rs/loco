//! Rows of unit AU (D209) triaged to a known gap (persistence); see GAPS-PP.
#![allow(non_snake_case)]
use loco_orm_conformance::ar::au::{InvalidOwner, TouchPet};
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn timestamp__test_saving_a_new_record_belonging_to_invalid_parent_with_touch_should_not_raise_exception(
) {
    let cx = Cx::new(&["owners", "pets"]).await;
    let tx = cx.tx().await;
    let owners = InvalidOwner::query().count().on(&tx).await.expect("count");
    // `Pet.new(owner: invalid_owner).save!`: the pet is saved, the invalid owner is not. The saved pet does not
    // carry the owner, so it is the pet's own column, and the table, that say the owner has no row.
    let pet = Graph::create(TouchPet::new())
        .belongs_to(TouchPet::owner, InvalidOwner::new())
        .save()
        .on(&tx)
        .await
        .expect("saved");
    let after = InvalidOwner::query().count().on(&tx).await.expect("count");
    check("L337", &(pet.owner_id.is_none() && after == owners));
}
