//! `associations/eager_test.rb` rows rechecked under the build-it rule (unit XB, sprint).
#![allow(non_snake_case)]

use crate::common::relation;
use loco_orm_conformance::ar::assoc::f1::{Comment, Post};
use loco_orm_conformance::ar::assoc::k1 as k;
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["posts", "comments", "authors", "author_addresses"];

#[tokio::test]
async fn associations__eager__test_loading_from_an_association_that_has_a_hash_of_conditions() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Author.includes(:hello_posts_with_hash_conditions).find(david.id).hello_posts`
    let david = k::Author::query()
        .filter(k::Author::name.eq("David"))
        .with(k::Author::hello_posts_with_hash_conditions)
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    check_held(
        "L381",
        &["refute_empty"],
        !david.hello_posts_with_hash_conditions().is_empty(),
    );
}

#[tokio::test]
async fn associations__eager__test_belongs_to_association_ignores_the_scoping() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Post.where("1=0").scoping { .. }`: a scope is a query here, so the association read never sees
    // it; the three reads (`Comment.find(1).post`, `preload(:post)`, `eager_load(:post)`) agree.
    let comment = Comment::find(Id::new(1), &tx).await.unwrap();
    let plain = comment.related(Comment::post).first(&tx).await.unwrap();
    check("L1411", &plain);
    let preloaded = Comment::query()
        .with(Comment::post)
        .find(Id::new(1), &tx)
        .await
        .unwrap();
    check("L1412", preloaded.post());
    let joined = Comment::query()
        .join(Comment::post)
        .with(Comment::post)
        .filter(Comment::id.eq(Id::new(1)))
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L1413", joined.post());
}

#[tokio::test]
async fn associations__eager__test_has_many_association_ignores_the_scoping() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = Post::find(Id::new(1), &tx).await.unwrap();
    let comments = post.related(Post::comments).all(&tx).await;
    check("L1421", &relation("Comment", &comments));
    let preloaded = Post::query()
        .with(Post::comments)
        .find(Id::new(1), &tx)
        .await
        .map(|p| p.comments().to_vec());
    check("L1422", &relation("Comment", &preloaded));
    let joined = Post::query()
        .join(Post::comments)
        .with(Post::comments)
        .filter(Post::id.eq(Id::new(1)))
        .first(&tx)
        .await
        .map(|p| p.map(|p| p.comments().to_vec()).unwrap_or_default());
    check("L1423", &relation("Comment", &joined));
}
