//! Rows of unit AU (D209) triaged to a known gap (persistence); see GAPS-PP.
#![allow(non_snake_case)]
use loco_orm_conformance::ar::au::{InvalidOwner, TouchPet};
use loco_orm_conformance::oracle::{known_gap, Dialect};
use loco_orm_conformance::prelude::*;

fn gap(slug: &str) -> bool {
    known_gap(Dialect::Sqlite, slug) || known_gap(Dialect::Postgres, slug)
}

#[tokio::test]
async fn timestamp__test_saving_a_new_record_belonging_to_invalid_parent_with_touch_should_not_raise_exception() {
    let cx = Cx::new(&["owners", "pets"]).await;
    let tx = cx.tx().await;
    let owners = InvalidOwner::query().count(&tx).await.expect("count");
    // `Pet.new(owner: invalid_owner).save!`: the pet is saved, the invalid owner stays unsaved.
    Graph::create(TouchPet::new())
        .belongs_to(TouchPet::owner, InvalidOwner::new())
        .save(&tx)
        .await
        .expect("saved");
    let owner_stayed_new = InvalidOwner::query().count(&tx).await.expect("count") == owners;
    check("L337", &owner_stayed_new);
}

