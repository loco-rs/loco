//! `scoping/named_scoping_test.rb`, the rows that build on top of a scope (D123).
//!
//! A named scope is a function on the model (`Topic.approved` is `where(approved: true)`).
//! Rails builds `scope.new` / `scope.create` and reads the draft; a draft is not read back
//! here, so the row is created through the query (`Query::create`) and read as stored.

use loco_orm::__private::Model;
use loco_orm_conformance::models::Topic;
use loco_orm_conformance::prelude::*;

/// `fixtures :posts, :authors, :topics, :comments, :author_addresses`
/// (`named_scoping_test.rb:15`); the rows ported here read topics only.
const FIXTURES: &[&str] = &["topics"];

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
