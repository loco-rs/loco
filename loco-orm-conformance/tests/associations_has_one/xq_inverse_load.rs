//! `inverse_associations_test.rb`
//! `that_we_can_load_associations_that_have_the_same_reciprocal_name_from_different_models` (D3611):
//! `Interest` belongs to a `Zine` and a `Human`, both of which name their side `interests`; reading
//! both from one interest works (`assert_nothing_raised`).
use loco_orm::Model as _;
use loco_orm_conformance::ar::assoc::hs::HsInterest;
use loco_orm_conformance::oracle::check_holds;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn associations__inverse_associations__test_that_we_can_load_associations_that_have_the_same_reciprocal_name_from_different_models(
) {
    let cx = Cx::new(&["humans", "interests", "zines"]).await;
    let tx = cx.tx().await;
    let interest = HsInterest::query()
        .order(HsInterest::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let zine = interest.related(HsInterest::zine).first().on(&tx).await;
    let human = interest.related(HsInterest::human).first().on(&tx).await;
    check_holds("L1063", zine.is_ok() && human.is_ok_and(|h| h.is_some()));
}
