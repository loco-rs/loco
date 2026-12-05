//! `scoping/named_scoping_test.rb` (D118).

use loco_orm_conformance::oracle::Dialect as OracleDialect;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn scoping__named_scoping__test_calling_merge_at_first_in_scope() {
    // The value is `Topic.calling_merge_at_first_in_scope.to_a`, whole `Topic` records whose
    // `content` is a serialized attribute (GAPS-PP `serialized-attribute`). The merge itself
    // (`Topic::query().merge(replied())` as a scope function) is `merged_scope_function`.
    if known_gap(OracleDialect::Sqlite, "serialized-attribute")
        || known_gap(OracleDialect::Postgres, "serialized-attribute")
    {
        return;
    }
}

use loco_orm_conformance::ar::assoc::q2;

/// `fixtures :posts, :authors, :topics, :comments, :author_addresses` (`named_scoping_test.rb:17`).
const FIXTURES: &[&str] = &["posts", "authors", "topics", "comments", "author_addresses"];

/// `comments(:welcome)`'s post: `posts(:welcome)`.
async fn welcome(db: &impl Executor) -> q2::Post {
    q2::Post::query().find(1, db).await.unwrap()
}

#[tokio::test]
async fn scoping__named_scoping__test_scopes_are_cached_on_associations() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = welcome(&tx).await;
    let cache = Cached::new(&tx);
    // `scope :containing_the_letter_e, -> { where("comments.body LIKE '%e%'") }`.
    let scoped = || post.related(q2::Post::comments).filter(q2::Comment::body.contains("e"));
    let (_, sql) = capture(scoped().all(&cache)).await;
    check("L542", &sql.statements.len());
    let (_, sql) = capture(scoped().all(&cache)).await;
    check("L543", &sql.statements.len());
}

#[tokio::test]
async fn scoping__named_scoping__test_scopes_with_arguments_are_cached_on_associations() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = welcome(&tx).await;
    let cache = Cached::new(&tx);
    // `scope :limit_by, ->(l) { limit(l) }`.
    let limit_by = |n: u64| post.related(q2::Post::comments).limit(n);
    let (one, sql) = capture(limit_by(1).all(&cache)).await;
    check("L551", &sql.statements.len());
    check("L552", &one.map(|v| v.len()));
    let (two, sql) = capture(limit_by(2).all(&cache)).await;
    check("L554", &sql.statements.len());
    check("L555", &two.map(|v| v.len()));
    let (_, sql) = capture(limit_by(1).all(&cache)).await;
    check("L557", &sql.statements.len());
    let (_, sql) = capture(limit_by(2).all(&cache)).await;
    check("L558", &sql.statements.len());
}
