//! `scoping/relation_scoping_test.rb`: the STI row (unit T3, D126).
//!
//! `Comment.unscoped { .. }` is a query that is not scoped; a subtype's `type IN (..)` stays on
//! it even so (D116), so `SpecialComment.find(1)` of a plain comment is `RecordNotFound`.

use loco_orm_conformance::ar::assoc::t3::{Comment, SpecialComment};
use loco_orm_conformance::prelude::*;

/// `fixtures :authors, :author_addresses, :developers, :projects, :comments, :posts,
/// :developers_projects` (`relation_scoping_test.rb:15`).
const FIXTURES: &[&str] = &[
    "authors", "author_addresses", "developers", "projects", "comments", "posts",
    "developers_projects",
];

#[tokio::test]
async fn scoping__relation_scoping__test_scoping_respects_sti_constraint() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check("L333", &Comment::unscoped().find(1, &tx).await);
    check_err("L334", &SpecialComment::unscoped().find(1, &tx).await);
}
