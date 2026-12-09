//! `relation/select_test.rb` (D118).

use loco_orm_conformance::oracle::Dialect as OracleDialect;

/// A gap on both dialects.
fn gap(slug: &str) -> bool {
    known_gap(OracleDialect::Sqlite, slug) || known_gap(OracleDialect::Postgres, slug)
}
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn relation__select__test_merging_select_from_different_model() {
    // `posts.merge(comments.select(:body))` adds a column of the merged-in model to the select
    // list: `Select::merge_select` appends the other projection's columns, adds its conditions
    // and answers the rows of both projections.
    let cx = Cx::new(&["posts", "comments"]).await;
    let tx = cx.tx().await;
    let posts = Post::query()
        .join(Post::comments)
        .select((Post::id, Post::title));
    let comments = Comment::filter(Comment::body.eq("Thank you for the welcome"));
    for n in 0..2 {
        let ((id, title), body) = posts
            .clone()
            .merge_select(comments.clone().select(Comment::body))
            .first(&tx)
            .await
            .unwrap()
            .unwrap();
        let sfx = if n == 0 { String::new() } else { format!("#{n}") };
        check(&format!("L166{sfx}"), &id);
        check(&format!("L167{sfx}"), &title);
        check(&format!("L168{sfx}"), &body);
    }
}

// ---- `reselect` (unit DS, D217) ----------------------------------------------------------------
//
// `reselect` replaces the select list; a typed projection is built by one `select`, so the
// replaced list is never written. The rows compare the text of the statement.

use loco_orm_conformance::ar::assoc::mg::PostWithDefaultSelect;
use loco_orm_conformance::ar::assoc::{Comment, Post};
use loco_orm_conformance::ar::ds::TitleAs;

#[tokio::test]
async fn relation__select__test_reselect() {
    let cx = Cx::new(&["posts", "comments"]).await;
    let tx = cx.tx().await;
    // `Post.select(:title, :body).reselect(:title)`.
    let q = Post::query()
        .select((Post::title, Post::body))
        .reselect(Post::title);
    check("L120", &q.to_sql_inline(tx.dialect()));
}

#[tokio::test]
async fn relation__select__test_reselect_with_default_scope_select() {
    let cx = Cx::new(&["posts"]).await;
    let tx = cx.tx().await;
    // `PostWithDefaultSelect`: `default_scope { select(:author_id) }`; `reselect(:title)` replaces it.
    let q = PostWithDefaultSelect::query().reselect(PostWithDefaultSelect::title);
    check("L127", &q.to_sql_inline(tx.dialect()));
}

#[tokio::test]
async fn relation__select__test_reselect_with_hash_argument() {
    let cx = Cx::new(&["posts", "comments"]).await;
    let tx = cx.tx().await;
    // `Post.select(:title, :body).reselect(:title, posts: { title: :post_title })`: the table-keyed
    // hash is the column of `Post` under a name.
    let q = Post::query()
        .select((Post::title, Post::body))
        .reselect((Post::title, Post::title.as_(TitleAs::post_title)));
    check("L133", &q.to_sql_inline(tx.dialect()));
}

#[tokio::test]
async fn relation__select__test_reselect_with_one_level_hash_argument() {
    let cx = Cx::new(&["posts", "comments"]).await;
    let tx = cx.tx().await;
    // `Post.select(:title, :body).reselect(:title, title: :post_title)`: the one-level hash names
    // a column of the model itself; a reselect of a reselect keeps only the last list.
    let q = Post::query()
        .select((Post::title, Post::body))
        .reselect(Post::title)
        .reselect((Post::title, Post::title.as_(TitleAs::post_title)));
    check("L139", &q.to_sql_inline(tx.dialect()));
}
