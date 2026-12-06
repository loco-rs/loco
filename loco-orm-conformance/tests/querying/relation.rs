//! The merge rows of `relation_test.rb` (D118), over the `ar::assoc::r1` chain
//! `Author -> Post -> Comment -> Rating`.
//!
//! The hash forms (`merge where: {..}`), `merge(nil)` and `merge(true)` have no typed
//! spelling: `merge` takes a `Query`, so the hash rows are `na(R03)` and the nil/false/true
//! rows are compile-fail (`tests/ui/relation__test_merge*.rs`).

use loco_orm_conformance::ar::assoc::r1::{Author, Comment, Post, Rating};
use loco_orm_conformance::oracle::Dialect as OracleDialect;
use loco_orm_conformance::prelude::*;

/// `fixtures :posts, :comments, :authors, :author_addresses, :ratings, :categorizations`
/// (`relation_test.rb:12`).
const FIXTURES: &[&str] = &[
    "posts",
    "comments",
    "authors",
    "author_addresses",
    "ratings",
    "categorizations",
];

fn gap(slug: &str) -> bool {
    known_gap(OracleDialect::Sqlite, slug) || known_gap(OracleDialect::Postgres, slug)
}

#[tokio::test]
async fn relation__test_merging_readonly_false() {
    // `relation.readonly(false)` and its merge in both directions: loco-orm has no
    // `readonly` state on a query.
    if gap("merge-readonly") {
        return;
    }
}

#[tokio::test]
async fn relation__test_relation_merging_with_merged_joins_as_symbols() {
    // `SpecialComment` is an STI subclass of `Comment`; `special_comments` is its association.
    if gap("merge-special-comment") {
        return;
    }
}

#[tokio::test]
async fn relation__test_relation_merging_with_merged_symbol_joins_keeps_inner_joins() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (rows, sql) = capture(
        Author::query()
            .join(Author::posts)
            .merge_joined(Post::query().join(Post::comments))
            .all(&tx),
    )
    .await;
    rows.unwrap();
    let inner: usize = sql
        .statements
        .iter()
        .map(|s| s.matches("INNER JOIN").count())
        .sum();
    check("L247", &inner);
    check("L248", &!sql.statements.iter().any(|s| s.contains("LEFT")));
}

#[tokio::test]
async fn relation__test_relation_merging_with_merged_symbol_joins_has_correct_size_and_count() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let merged = || {
        Author::query()
            .join(Author::posts)
            .merge_joined(Post::query().join(Post::comments))
    };
    // `Comment.where(post_id: post_ids_with_author).pluck(:id)`: one entry per comment.
    let with_author = Post::query()
        .join(Post::author)
        .select(Post::id)
        .all(&tx)
        .await
        .unwrap();
    let comments = Comment::filter(Comment::post_id.in_list(with_author))
        .count(&tx)
        .await
        .unwrap();
    check("L258", &merged().count(&tx).await.unwrap());
    let _ = comments;
    check("L259", &merged().all(&tx).await.unwrap().len());
}

#[tokio::test]
async fn relation__test_relation_merging_with_merged_symbol_joins_is_aliased() {
    // `authors` is joined twice (`joins(:author)` and `Categorization.joins(:author)`); Rails
    // aliases the second as `authors_categorizations`. A table is joined once (D118).
    if gap("merge-join-alias") {
        return;
    }
}

#[tokio::test]
async fn relation__test_relation_with_merged_joins_aliased_works() {
    if gap("merge-join-alias") {
        return;
    }
}

#[tokio::test]
async fn relation__test_relation_merging_with_joins_as_join_dependency_pick_proper_parent() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = Post::new()
        .title("haha")
        .body("huhu")
        .create(&tx)
        .await
        .unwrap();
    let comment = Comment::new()
        .post_id(post.id)
        .body("hu")
        .create(&tx)
        .await
        .unwrap();
    for _ in 0..3 {
        Rating::new()
            .comment_id(Some(comment.id))
            .create(&tx)
            .await
            .unwrap();
    }
    let relation = Post::query()
        .join(Post::comments)
        .merge_joined(Comment::query().join(Comment::ratings))
        .filter(Post::id.eq(post.id));
    check(
        "L293",
        &relation.select(Post::id).all(&tx).await.unwrap().len(),
    );
}

#[tokio::test]
async fn relation__test_relation_merging_with_merged_joins_as_strings() {
    // `joins("LEFT OUTER JOIN ratings ON ...")` over `SpecialComment` rows, grouped.
    if gap("merge-special-comment") {
        return;
    }
}

#[tokio::test]
async fn relation__test_relation_merging_keeps_joining_order() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let authors = || Author::filter(Author::id.eq(Id::new(1)));
    let posts = || Post::query().join(Post::author).merge_joined(authors());
    let comments = || Comment::query().join(Comment::post).merge_joined(posts());
    let ratings = Rating::query()
        .join(Rating::comment)
        .merge_joined(comments());
    check("L342", &ratings.count(&tx).await.unwrap());
}
