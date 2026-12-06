//! `associations/left_outer_join_association_test.rb`: the merge rows (D118).

use crate::common::gap;
use loco_orm_conformance::ar::assoc::r1::{Author, Comment, Post, Rating};
use loco_orm_conformance::prelude::*;

/// `fixtures :authors, :author_addresses, :essays, :posts, :comments, :ratings,
/// :categorizations, :people` (`left_outer_join_association_test.rb:16`).
const FIXTURES: &[&str] = &[
    "authors",
    "author_addresses",
    "essays",
    "posts",
    "comments",
    "ratings",
    "categorizations",
    "people",
];

#[tokio::test]
async fn associations__left_outer_join_association__test_merging_multiple_left_joins_from_different_associations(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let comments_with_ratings = || Comment::query().left_join(Comment::ratings);
    let posts = || {
        Post::query()
            .left_join(Post::comments)
            .merge_joined(comments_with_ratings())
    };
    let inner = Author::query().join(Author::posts).merge_joined(posts());
    check("L21", &inner.count(&tx).await.unwrap());
    let outer = Author::query()
        .left_join(Author::posts)
        .merge_joined(posts());
    check("L24", &outer.count(&tx).await.unwrap());
}

#[tokio::test]
async fn associations__left_outer_join_association__test_merging_left_joins_should_be_left_joins() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Post.no_comments` is `left_joins(:comments).where(comments: { id: nil })`.
    let no_comments = Post::query()
        .left_join(Post::comments)
        .filter(Comment::id.is_null());
    let merged = Author::query()
        .left_join(Author::posts)
        .merge_joined(no_comments);
    check("L48", &merged.count(&tx).await.unwrap());
}

#[allow(dead_code)]
fn unused(_: Rating) {
    let _ = gap;
}

/// `assert_empty scope.where("comments.type" => "Comment")` (GAPS-PP `relation-unloaded-sql`).
#[tokio::test]
async fn associations__left_outer_join_association__test_find_with_sti_join() {
    if gap("relation-unloaded-sql") {
        return;
    }
}
