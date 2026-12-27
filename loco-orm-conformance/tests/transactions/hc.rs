//! Rows of unit HC (D223): `author.update(name: nil, post_ids: [])`, the attributes and the
//! collection written in one transaction (`Graph::update(..).set_ids(..)`).
#![allow(non_snake_case)]
use loco_orm_conformance::ar::hc;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &[
    "topics",
    "developers",
    "authors",
    "author_addresses",
    "posts",
];

#[tokio::test]
async fn transactions__test_update_should_rollback_on_failure() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = hc::Author::find(1).on(&tx).await.unwrap();
    let posts_count = author
        .related(hc::Author::posts)
        .count()
        .on(&tx)
        .await
        .unwrap();
    check("L657", &(posts_count > 0));
    let saved = Graph::update(
        author
            .clone()
            .change()
            .set(hc::Author::name, None::<String>),
    )
    .set_ids(hc::Author::posts, Vec::<Id<hc::Post>>::new())
    .save()
    .on(&tx)
    .await;
    // `status = author.update(..)`: the return value of the update.
    let status = saved.is_ok();
    check("L659", &status);
    check(
        "L660",
        &author
            .related(hc::Author::posts)
            .count()
            .on(&tx)
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn transactions__test_update_should_rollback_on_failure_2() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = hc::Author::find(1).on(&tx).await.unwrap();
    let posts_count = author
        .related(hc::Author::posts)
        .count()
        .on(&tx)
        .await
        .unwrap();
    check("L666", &(posts_count > 0));
    let saved = Graph::update(
        author
            .clone()
            .change()
            .set(hc::Author::name, None::<String>),
    )
    .set_ids(hc::Author::posts, Vec::<Id<hc::Post>>::new())
    .save()
    .on(&tx)
    .await;
    check_err("L667", &saved);
    check(
        "L670",
        &author
            .related(hc::Author::posts)
            .count()
            .on(&tx)
            .await
            .unwrap(),
    );
}

/// `Author.create!(name: "foo")`, then `name = nil; save`: the save fails validation and the
/// record is still a persisted one. A persisted row is a value of the model type, so
/// "not `new_record`?" is that the row is still there (D575).
#[tokio::test]
async fn transactions__test_transaction_state_is_cleared_when_record_is_persisted() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = hc::Author::new()
        .set(hc::Author::name, "foo")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let id = author.id;
    let saved = author
        .change()
        .set(hc::Author::name, None::<String>)
        .update()
        .on(&tx)
        .await;
    check("L650", &!matches!(saved, Err(Error::Validation(_))));
    let found = hc::Author::find(id).on(&tx).await;
    check("L651", &found.is_ok());
}
