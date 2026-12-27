//! Unit EP (D248): finder rows over eager loads under a limit.
#![allow(non_snake_case)]

use loco_orm_conformance::ar::ep::{EpComment, EpPost, EpPostsComments, EpRating};
use loco_orm_conformance::prelude::*;

const POSTS: &[&str] = &["posts", "authors", "author_addresses", "comments"];

#[tokio::test]
async fn finder__test_eager_load_for_no_has_many_with_limit_and_joins_for_has_many() {
    let cx = Cx::new(POSTS).await;
    let tx = cx.tx().await;
    // `Post.eager_load(:author).joins(comments: :post)`: a post is one record however many comments
    // join to it, and a limit cuts posts, not joined rows.
    let relation = EpPost::query()
        .eager_load(EpPost::author)
        .joins(EpPost::comments)
        .join_alias::<EpPostsComments, _, _>(EpComment::post);
    let all = relation.clone().all().on(&tx).await.unwrap();
    check("L1895", &all.len());
    let limited = relation.limit(5).all().on(&tx).await.unwrap();
    check("L1896", &limited.len());
}

#[tokio::test]
async fn finder__test_eager_load_for_no_has_many_with_limit_and_left_joins_for_has_many() {
    let cx = Cx::new(POSTS).await;
    let tx = cx.tx().await;
    let relation = EpPost::query()
        .eager_load(EpPost::author)
        .left_joins(EpPost::comments)
        .left_join_alias::<EpPostsComments, _, _>(EpComment::post);
    let all = relation.clone().all().on(&tx).await.unwrap();
    check("L1901", &all.len());
    let limited = relation.limit(11).all().on(&tx).await.unwrap();
    check("L1902", &limited.len());
}

#[tokio::test]
async fn finder__test_find_with_eager_loading_collection_and_ordering_by_collection_primary_key() {
    let cx = Cx::new(&["authors", "posts", "comments", "ratings"]).await;
    let tx = cx.tx().await;
    // `eager_load(comments: :ratings).order("posts.id, ratings.id, comments.id").first`
    let found = EpPost::query()
        .eager_load(EpPost::comments.eager_load(EpComment::ratings))
        .order(EpPost::id)
        .order(EpRating::id)
        .order(EpComment::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L1853", &*found);
}
