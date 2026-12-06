//! `null_relation_test.rb` (D118).

use loco_orm_conformance::ar::assoc::r1::{Comment, Post};
use loco_orm_conformance::prelude::*;

/// `fixtures :posts, :comments` (`null_relation_test.rb:11`).
const FIXTURES: &[&str] = &["posts", "comments"];

#[tokio::test]
async fn null_relation__test_null_relation_used_with_constraints() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = Post::query()
        .order_by(Post::id.asc())
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    // `scope = post.comments.merge(Post.none)`: the `none` of another model empties the scope.
    let (n, sql) = capture(
        Comment::filter(Comment::post_id.eq(post.id))
            .merge_none(&Post::query().none())
            .count(&tx),
    )
    .await;
    n.unwrap();
    check("L64", &sql.statements.len());
}
