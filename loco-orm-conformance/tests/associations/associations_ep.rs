//! Unit EP (D248): eager loading and preload statement shape.
#![allow(non_snake_case)]

use loco_orm_conformance::ar::ep::EpAuthor;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["authors", "author_addresses", "posts", "comments"];

#[tokio::test]
async fn associations__eager__test_preloading_of_instance_dependent_associations_is_supported() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Author.preload(:posts_with_signature)`: the scope reads each owner, one statement each.
    let authors = EpAuthor::query()
        .with(EpAuthor::posts_with_signature)
        .order_by(EpAuthor::id)
        .all(&tx)
        .await
        .unwrap();
    check("L1507", &authors.is_empty());
}

#[tokio::test]
async fn associations__eager__test_eager_loading_of_instance_dependent_associations_is_not_supported() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let result = EpAuthor::query()
        .eager_load(EpAuthor::posts_with_signature)
        .all(&tx)
        .await;
    check_err("L1515", &result);
    let message = result.unwrap_err().to_string();
    check_match(
        "L1518",
        &message,
        "association scope 'posts_with_signature' is",
    );
}

#[tokio::test]
async fn associations__eager__test_preloading_of_optional_instance_dependent_associations_is_supported() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let authors = EpAuthor::query()
        .with(EpAuthor::posts_mentioning_author)
        .order_by(EpAuthor::id)
        .all(&tx)
        .await
        .unwrap();
    check("L1523", &authors.is_empty());
}

#[tokio::test]
async fn associations__eager__test_eager_loading_of_optional_instance_dependent_associations_is_not_supported() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let result = EpAuthor::query()
        .eager_load(EpAuthor::posts_mentioning_author)
        .all(&tx)
        .await;
    check_err("L1531", &result);
    let message = result.unwrap_err().to_string();
    check_match(
        "L1534",
        &message,
        "association scope 'posts_mentioning_author' is",
    );
}
