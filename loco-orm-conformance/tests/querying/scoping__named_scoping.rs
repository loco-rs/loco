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

use loco_orm::__private::Model;
use loco_orm_conformance::models::Topic;

/// `scope :approved, -> { where(approved: true) }`.
fn approved(q: Query<Topic>) -> Query<Topic> {
    q.filter(Topic::approved.eq(true))
}
/// `scope :rejected, -> { where(approved: false) }`.
fn rejected(q: Query<Topic>) -> Query<Topic> {
    q.filter(Topic::approved.eq(false))
}
/// `scope :by_lifo, -> { where(author_name: "lifo") }`.
fn by_lifo(q: Query<Topic>) -> Query<Topic> {
    q.filter(Topic::author_name.eq("lifo"))
}

#[tokio::test]
async fn scoping__named_scoping__test_should_build_on_top_of_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = approved(Topic::query()).create(Topic::new(), &tx).await.unwrap();
    check("L313", &topic.approved.is_some_and(|a| a));
}

#[tokio::test]
async fn scoping__named_scoping__test_should_build_new_on_top_of_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = approved(Topic::query()).create(Topic::new(), &tx).await.unwrap();
    check("L318", &topic.approved.is_some_and(|a| a));
}

#[tokio::test]
async fn scoping__named_scoping__test_should_create_on_top_of_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = approved(Topic::query()).create(Topic::new(), &tx).await.unwrap();
    check("L323", &topic.approved.is_some_and(|a| a));
}

#[tokio::test]
async fn scoping__named_scoping__test_should_create_with_bang_on_top_of_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `create!`: the Rust `create` already returns the validation error.
    let topic = approved(Topic::query()).create(Topic::new(), &tx).await.unwrap();
    check("L328", &topic.approved.is_some_and(|a| a));
}

#[tokio::test]
async fn scoping__named_scoping__test_should_build_on_top_of_chained_scopes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = by_lifo(approved(Topic::query())).create(Topic::new(), &tx).await.unwrap();
    check("L333", &topic.approved.is_some_and(|a| a));
    check("L334", &topic.author_name);
}

#[tokio::test]
async fn scoping__named_scoping__test_chaining_applies_last_conditions_when_creating() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `refute_predicate post, :approved?` records `true` (the refutation held).
    let post = rejected(Topic::query()).create(Topic::new(), &tx).await.unwrap();
    check("L456", &!post.approved.is_some_and(|a| a));
    let post = approved(rejected(Topic::query())).create(Topic::new(), &tx).await.unwrap();
    check("L459", &post.approved.is_some_and(|a| a));
    let post = rejected(approved(Topic::query())).create(Topic::new(), &tx).await.unwrap();
    check("L462", &!post.approved.is_some_and(|a| a));
    let post = approved(rejected(approved(Topic::query()))).create(Topic::new(), &tx).await.unwrap();
    check("L465", &post.approved.is_some_and(|a| a));
}

// ---- STI rows (unit T3, D126) ----------------------------------------------------------------
mod sti {
    use loco_orm_conformance::ar::assoc::t3::{Post, SpecialComment, SpecialPost};
    use loco_orm_conformance::prelude::*;

    const FIXTURES: &[&str] = &["posts", "authors", "topics", "comments", "author_addresses"];

    /// A scope is a function on the model; the subtype inherits it and keeps its `type`.
    #[tokio::test]
    async fn scoping__named_scoping__test_scope_with_sti() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        check("L156", &Post::containing_the_letter_a().count(&tx).await.unwrap());
        check("L157", &SpecialPost::containing_the_letter_a().count(&tx).await.unwrap());
    }

    /// `SpecialComment.where(body: "go wild").created.count`: `created` is `all`.
    #[tokio::test]
    async fn scoping__named_scoping__test_subclass_merges_scopes_properly() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let n = SpecialComment::query().filter(SpecialComment::body.eq("go wild")).count(&tx).await;
        check("L596", &n.unwrap());
    }
}
