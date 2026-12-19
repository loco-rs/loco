//! `relation/structural_compatibility_test.rb` (D623). Rails asks `left.structurally_compatible?(right)`;
//! here the same question is asked of `Query::or`, the one place a pair of queries has to be
//! compatible (D118): it builds when the queries differ only in their conditions and fails with
//! `Error::Configuration` when anything structural differs.

use loco_orm_conformance::ar::assoc::Post;
use loco_orm_conformance::prelude::*;

/// `fixtures :posts` (`structural_compatibility_test.rb:8`).
const FIXTURES: &[&str] = &["posts"];

#[tokio::test]
async fn relation__structural_compatibility__test_compatible_values() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let compatible = Post::filter(Post::id.eq(Id::new(1)))
        .or(Post::filter(Post::id.eq(Id::new(2))))
        .all()
        .on(&tx)
        .await
        .is_ok();
    check("L14", &compatible);
}

#[tokio::test]
async fn relation__structural_compatibility__test_incompatible_single_value_relations() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let compatible = Post::query()
        .distinct()
        .filter(Post::id.eq(Id::new(1)))
        .or(Post::filter(Post::id.in_list([Id::new(2), Id::new(3)])))
        .all()
        .on(&tx)
        .await
        .is_ok();
    check("L21", &compatible);
}

#[tokio::test]
async fn relation__structural_compatibility__test_incompatible_multi_value_relations() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let compatible = Post::query()
        .order(Post::body.asc())
        .filter(Post::id.eq(Id::new(1)))
        .or(Post::filter(Post::id.in_list([Id::new(2), Id::new(3)])).order(Post::id.desc()))
        .all()
        .on(&tx)
        .await
        .is_ok();
    check("L28", &compatible);
}

#[tokio::test]
async fn relation__structural_compatibility__test_incompatible_unscope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let compatible = Post::query()
        .order(Post::body.asc())
        .filter(Post::id.eq(Id::new(1)))
        .unscope(loco_orm::Clause::Order)
        .or(Post::query()
            .order(Post::body.asc())
            .filter(Post::id.eq(Id::new(2))))
        .all()
        .on(&tx)
        .await
        .is_ok();
    check("L35", &compatible);
}
