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

/// The author, after an update of it that failed its validation, is still a persisted one (D6200).
#[tokio::test]
async fn transactions__test_transaction_state_is_cleared_when_record_is_persisted() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = hc::Author::new().set(hc::Author::name, "foo");
    let author = author.create_saved().on(&tx).await.unwrap();
    let nameless = author.dup().into_record().change();
    let nameless = nameless.set(hc::Author::name, None::<String>);
    let saved = nameless.update_saved().on(&tx).await;
    check("L650", &!matches!(saved, Err(Error::Validation(_))));
    check("L651", &!author.new_record());
}
