//! `associations_test.rb` target-merging rows (unit XB, sprint). Rails keeps created records in a
//! collection's in-memory target and merges them with what the query finds; here every read is a
//! query, so the rows check what that merge must give: a record the scope does not match is not in
//! the collection, and one that starts or stops matching is.
#![allow(non_snake_case)]

use loco_orm_conformance::ar::eg::EgMember;
use loco_orm_conformance::ar::ij::{Author, Post};
use loco_orm_conformance::ar::na::Membership;
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &[
    "authors",
    "author_addresses",
    "posts",
    "members",
    "memberships",
];

async fn blarpy(tx: &Transaction<'_>) -> EgMember {
    EgMember::query()
        .filter(EgMember::name.eq("Blarpy Winkup"))
        .first(tx)
        .await
        .unwrap()
        .unwrap()
}

#[tokio::test]
async fn associations__test_target_merging_ignores_persisted_in_memory_records() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = Author::query()
        .filter(Author::name.eq("David"))
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    let thinking = david.related(Author::thinking_posts);
    check(
        "L689",
        &thinking
            .clone()
            .all(&tx)
            .await
            .unwrap()
            .iter()
            .any(|p| p.title == "So I was thinking"),
    );
    // `david.thinking_posts.create!(title: "Something else entirely", ..)`: the scope does not match it.
    david
        .assoc(Author::thinking_posts)
        .create(
            Post::new()
                .title("Something else entirely")
                .body("Does not matter."),
            &tx,
        )
        .await
        .ok();
    check("L693", &thinking.clone().count(&tx).await.unwrap());
    check("L694", &thinking.all(&tx).await.unwrap().len());
}

#[tokio::test]
async fn associations__test_target_merging_ignores_persisted_in_memory_records_when_loaded_records_are_empty(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let member = blarpy(&tx).await;
    let favorites = || member.related(EgMember::favorite_memberships);
    check_held(
        "L699",
        &["assert_empty"],
        favorites().all(&tx).await.unwrap().is_empty(),
    );
    // `member.favorite_memberships.create!` is a favorite; `update!(favorite: false)` is not.
    let membership = member
        .assoc(EgMember::favorite_memberships)
        .create(Membership::new(), &tx)
        .await
        .unwrap();
    membership
        .change()
        .favorite(false)
        .update(&tx)
        .await
        .unwrap();
    check("L704", &favorites().all(&tx).await.unwrap());
}

#[tokio::test]
async fn associations__test_target_merging_recognizes_updated_in_memory_records() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let member = blarpy(&tx).await;
    let membership = Membership::new()
        .member_id(Some(Id::new(member.id.into_inner())))
        .favorite(false)
        .create(&tx)
        .await
        .unwrap();
    let favorites = || member.related(EgMember::favorite_memberships);
    check_held(
        "L711",
        &["assert_empty"],
        favorites().all(&tx).await.unwrap().is_empty(),
    );
    membership
        .change()
        .favorite(true)
        .update(&tx)
        .await
        .unwrap();
    check_held(
        "L715",
        &["refute_empty"],
        !favorites().all(&tx).await.unwrap().is_empty(),
    );
}

#[tokio::test]
async fn associations__test_size_differentiates_between_new_and_persisted_in_memory_records_when_loaded_records_are_empty(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let member = blarpy(&tx).await;
    let favorites = || member.related(EgMember::favorite_memberships);
    check_held(
        "L720",
        &["assert_empty"],
        favorites().all(&tx).await.unwrap().is_empty(),
    );
    let membership = member
        .assoc(EgMember::favorite_memberships)
        .create(Membership::new(), &tx)
        .await
        .unwrap();
    membership
        .change()
        .favorite(false)
        .update(&tx)
        .await
        .unwrap();
    // The size is asked twice (loaded and not loaded in Rails): each is a count.
    check("L728", &favorites().count(&tx).await.unwrap());
    check("L729", &favorites().count(&tx).await.unwrap());
}
