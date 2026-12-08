//! Unit EP (D248): finder rows over eager loads under a limit.
#![allow(non_snake_case)]

use loco_orm_conformance::ar::ep::{EpComment, EpPost, EpPostsComments};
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
        .join(EpPost::comments)
        .join_alias::<EpPostsComments, _, _>(EpComment::post);
    let all = relation.clone().all(&tx).await.unwrap();
    check("L1895", &all.len());
    let limited = relation.limit(5).all(&tx).await.unwrap();
    check("L1896", &limited.len());
}

#[tokio::test]
async fn finder__test_eager_load_for_no_has_many_with_limit_and_left_joins_for_has_many() {
    let cx = Cx::new(POSTS).await;
    let tx = cx.tx().await;
    let relation = EpPost::query()
        .eager_load(EpPost::author)
        .left_join(EpPost::comments)
        .left_join_alias::<EpPostsComments, _, _>(EpComment::post);
    let all = relation.clone().all(&tx).await.unwrap();
    check("L1901", &all.len());
    let limited = relation.limit(11).all(&tx).await.unwrap();
    check("L1902", &limited.len());
}
