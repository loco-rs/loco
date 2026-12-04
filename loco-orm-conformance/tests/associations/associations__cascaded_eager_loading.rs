//! `associations/cascaded_eager_loading_test.rb`.
//!
//! `includes(posts: :comments)` is `.with(Author::posts.with(Post::comments))`: one statement per
//! level (D61), and the loaded accessors (`posts()`, `comments()`) read memory only. Rows that
//! need models outside `ar::assoc` (`Category`, `Categorization`, `Vertex`, `Firm#account`) are
//! recorded as `assoc-fixture-models`; `eager_load` over a JOIN is `eager-load-join`.
use crate::common::gap;
use loco_orm_conformance::ar::assoc::{Author, Comment, Post};
use loco_orm_conformance::prelude::*;

/// `fixtures :authors, :author_addresses, :author_address_extras, :posts, :categories,
/// :categories_posts, :categorizations, :comments, :companies, :accounts, :tags, :taggings,
/// :ratings, :people, :readers, :vertices, :edges` (`cascaded_eager_loading_test.rb:17`).
const FIXTURES: &[&str] = &[
    "authors",
    "author_addresses",
    "posts",
    "categories",
    "categorizations",
    "comments",
    "companies",
    "accounts",
    "tags",
    "taggings",
    "people",
    "readers",
];

#[tokio::test]
async fn associations__cascaded_eager_loading__test_eager_association_loading_with_cascaded_two_levels() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let authors = Author::query()
        .with(Author::posts.with(Post::comments))
        .order_by(Author::id)
        .all(&tx)
        .await
        .unwrap();
    check("L22", &authors.len());
    check("L23", &authors[0].posts().len());
    check("L24", &authors[1].posts().len());
    check("L25", &authors[0].posts().iter().map(|p| p.comments().len()).sum::<usize>());
}

#[tokio::test]
async fn associations__cascaded_eager_loading__test_eager_association_loading_with_cascaded_two_levels_and_self_table_reference() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let authors = Author::query()
        .with(Author::posts.with(Post::comments).with(Post::author))
        .order_by(Author::id)
        .all(&tx)
        .await
        .unwrap();
    check("L101", &authors.len());
    check("L102", &authors[0].posts().len());
    check("L103", &authors[0].name);
    let mut names: Vec<String> = authors[0]
        .posts()
        .iter()
        .map(|p| p.author().map(|a| a.name.clone()).unwrap_or_default())
        .collect();
    names.dedup();
    check("L104", &names);
}

#[tokio::test]
async fn associations__cascaded_eager_loading__test_eager_association_loading_with_cascaded_two_levels_with_condition() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let authors = Author::query()
        .with(Author::posts.with(Post::comments))
        .filter(Author::id.eq(Id::<Author>::new(1)))
        .order_by(Author::id)
        .all(&tx)
        .await
        .unwrap();
    check("L109", &authors.len());
    check("L110", &authors[0].posts().len());
}

// ---- known gaps: the port stops on the row of GAPS-PP.md named by the slug ----

#[tokio::test]
async fn associations__cascaded_eager_loading__test_eager_association_loading_with_cascaded_two_levels_and_one_level() {
    // Rails L28: assoc-fixture-models
    if gap("assoc-fixture-models") {
        return;
    }
}

#[tokio::test]
async fn associations__cascaded_eager_loading__test_eager_association_loading_with_hmt_does_not_table_name_collide_when_joining_associations() {
    // Rails L38: eager-load-join
    if gap("eager-load-join") {
        return;
    }
}

#[tokio::test]
async fn associations__cascaded_eager_loading__test_cascaded_eager_association_loading_with_join_for_count() {
    // Rails L48: assoc-fixture-models
    if gap("assoc-fixture-models") {
        return;
    }
}

#[tokio::test]
async fn associations__cascaded_eager_loading__test_cascaded_eager_association_loading_with_duplicated_includes() {
    // Rails L57: eager-load-join
    if gap("eager-load-join") {
        return;
    }
}

#[tokio::test]
async fn associations__cascaded_eager_loading__test_cascaded_eager_association_loading_with_twice_includes_edge_cases() {
    // Rails L65: eager-load-join
    if gap("eager-load-join") {
        return;
    }
}

#[tokio::test]
async fn associations__cascaded_eager_loading__test_eager_association_loading_with_join_for_count() {
    // Rails L73: sti
    if gap("sti") {
        return;
    }
}

#[tokio::test]
async fn associations__cascaded_eager_loading__test_eager_association_loading_with_cascaded_two_levels_with_two_has_many_associations() {
    // Rails L91: assoc-fixture-models
    if gap("assoc-fixture-models") {
        return;
    }
}

#[tokio::test]
async fn associations__cascaded_eager_loading__test_eager_association_loading_with_cascaded_three_levels_by_ping_pong() {
    // Rails L113: sti
    if gap("sti") {
        return;
    }
}

#[tokio::test]
async fn associations__cascaded_eager_loading__test_eager_association_loading_where_first_level_returns_nil() {
    // Rails L166: assoc-fixture-models
    if gap("assoc-fixture-models") {
        return;
    }
}

#[tokio::test]
async fn associations__cascaded_eager_loading__test_preload_through_missing_records() {
    // Rails L174: assoc-fixture-models
    if gap("assoc-fixture-models") {
        return;
    }
}

#[tokio::test]
async fn associations__cascaded_eager_loading__test_eager_association_loading_with_missing_first_record() {
    // Rails L179: assoc-fixture-models
    if gap("assoc-fixture-models") {
        return;
    }
}

#[tokio::test]
async fn associations__cascaded_eager_loading__test_eager_association_loading_with_recursive_cascading_four_levels_has_many_through() {
    // Rails L184: assoc-fixture-models
    if gap("assoc-fixture-models") {
        return;
    }
}

#[tokio::test]
async fn associations__cascaded_eager_loading__test_eager_association_loading_with_recursive_cascading_four_levels_has_and_belongs_to_many() {
    // Rails L189: assoc-fixture-models
    if gap("assoc-fixture-models") {
        return;
    }
}

#[tokio::test]
async fn associations__cascaded_eager_loading__test_eager_association_loading_with_cascaded_interdependent_one_level_and_two_levels() {
    // Rails L194: assoc-fixture-models
    if gap("assoc-fixture-models") {
        return;
    }
}

#[tokio::test]
async fn associations__cascaded_eager_loading__test_preloaded_records_are_not_duplicated() {
    // Rails L205: assoc-fixture-models
    if gap("assoc-fixture-models") {
        return;
    }
}

#[tokio::test]
async fn associations__cascaded_eager_loading__test_preloading_across_has_one_constrains_loaded_records() {
    // Rails L215: assoc-fixture-models
    if gap("assoc-fixture-models") {
        return;
    }
}

#[tokio::test]
async fn associations__cascaded_eager_loading__test_preloading_across_has_one_through_constrains_loaded_records() {
    // Rails L236: assoc-fixture-models
    if gap("assoc-fixture-models") {
        return;
    }
}
