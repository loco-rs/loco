//! `inverse_associations_test.rb` rows reopened in the sprint (XL, D3117): "the same object" is the inverse slot of a loaded child
//! holding its owner, read with no statement of its own.
#![allow(non_snake_case)]

use loco_orm_conformance::ar::assoc::i1::{Human, Interest};
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["humans", "faces", "interests"];

#[tokio::test]
async fn associations__inverse_associations__test_parent_instance_should_be_shared_with_first_and_last_child(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let humans = Human::query()
        .order_by(Human::id.asc())
        .with(Human::interests)
        .all(&tx)
        .await
        .unwrap();
    let human = &humans[0];
    let interests = human.interests();
    check_held(
        "L562",
        &["assert"],
        interests.first().and_then(|i| i.human().map(|h| h.id)) == Some(human.id),
    );
    check_held(
        "L563",
        &["assert"],
        interests.last().and_then(|i| i.human().map(|h| h.id)) == Some(human.id),
    );
}

#[tokio::test]
async fn associations__inverse_associations__test_parent_instance_should_be_shared_with_first_n_and_last_n_children(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let humans = Human::query()
        .order_by(Human::id.asc())
        .with(Human::interests)
        .all(&tx)
        .await
        .unwrap();
    let human = &humans[0];
    let interests = human.interests();
    let n = interests.len();
    let at = |i: usize| interests.get(i).and_then(|c| c.human().map(|h| h.id)) == Some(human.id);
    check_held("L570", &["assert"], at(0));
    check_held("L571", &["assert"], at(1));
    check_held("L574", &["assert"], at(n - 2));
    check_held("L575", &["assert"], at(n - 1));
}

#[tokio::test]
async fn associations__inverse_associations__test_parent_instance_should_find_child_instance_using_child_instance_id(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let human = Human::new().create(&tx).await.unwrap();
    let interest = Interest::new().create(&tx).await.unwrap();
    human
        .assoc(Human::interests)
        .replace(std::slice::from_ref(&interest), &tx)
        .await
        .unwrap();
    let loaded = Human::filter(Human::id.eq(human.id))
        .with(Human::interests)
        .all(&tx)
        .await
        .unwrap();
    let interests = loaded[0].interests();
    let first = interests.first();
    let found = interests.iter().find(|c| c.id == interest.id);
    check_held(
        "L583",
        &["assert"],
        first.map(|c| c.id) == Some(interest.id),
    );
    check_held(
        "L584",
        &["assert"],
        found.map(|c| c.id) == Some(interest.id),
    );
    check_held(
        "L585",
        &["assert"],
        first.and_then(|c| c.human().map(|h| h.id)) == Some(human.id),
    );
    check_held(
        "L586",
        &["assert"],
        found.and_then(|c| c.human().map(|h| h.id)) == Some(human.id),
    );
}

#[tokio::test]
async fn associations__inverse_associations__test_with_has_many_inversing_should_have_single_record_when_setting_record_through_attribute_in_build_method(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let human = Human::new().create(&tx).await.unwrap();
    let mut interests = human.assoc(Human::interests).collection();
    interests.build(Interest::new());
    check("L806", &interests.size(&tx).await.unwrap());
    interests.save_built(&tx).await.unwrap();
    check("L808", &interests.size(&tx).await.unwrap());
}
