//! `associations/cascaded_eager_loading_test.rb`.
//!
//! `includes(posts: :comments)` is `.with(Author::posts.with(Post::comments))`: one statement per
//! level (D61), and the loaded accessors (`posts()`, `comments()`) read memory only. Rows that
//! need models outside `ar::assoc` (`Category`, `Categorization`, `Vertex`, `Firm#account`) are
//! recorded under their own slugs; `eager_load` over a JOIN is `eager-load-join`.
use crate::common::gap;
use loco_orm_conformance::ar::assoc::f1::{
    Author as F1Author, Category, Comment as F1Comment, Post as F1Post, Vertex,
};
use loco_orm_conformance::ar::assoc::{Author, Post};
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
    "vertices",
    "edges",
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
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let authors = F1Author::query()
        .with(F1Author::posts.with(F1Post::comments))
        .with(F1Author::categorizations)
        .order_by(F1Author::id)
        .all(&tx)
        .await
        .unwrap();
    check("L30", &authors.len());
    check("L31", &authors[0].posts().len());
    check("L32", &authors[1].posts().len());
    check("L33", &authors[0].posts().iter().map(|p| p.comments().len()).sum::<usize>());
    check("L34", &authors[0].categorizations().len());
    check("L35", &authors[1].categorizations().len());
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
    // `includes([{ posts: :comments }, :authors])` does not change a count; the `posts` side
    // is a habtm (GAPS-PP `relation-habtm`), so only the join and the `authors` preload run.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let categories = || Category::query().join(Category::categorizations);
    check("L51", &categories().count(&tx).await.unwrap());
    let loaded = categories().with(Category::authors).all(&tx).await.unwrap();
    check("L52", &loaded.len());
    check("L53", &categories().distinct().count(&tx).await.unwrap());
    let mut ids: Vec<i64> = loaded.iter().map(|c| c.id.into_inner()).collect();
    ids.sort();
    ids.dedup();
    check("L54", &ids.len());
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
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let authors = F1Author::query()
        .with(F1Author::posts.with(F1Post::comments).with(F1Post::categorizations))
        .order_by(F1Author::id)
        .all(&tx)
        .await
        .unwrap();
    check("L93", &authors.len());
    check("L94", &authors[0].posts().len());
    check("L95", &authors[1].posts().len());
    check("L96", &authors[0].posts().iter().map(|p| p.comments().len()).sum::<usize>());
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
    // Rails L166: association-scope
    if gap("association-scope") {
        return;
    }
}

#[tokio::test]
async fn associations__cascaded_eager_loading__test_preload_through_missing_records() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = F1Post::query()
        .filter(F1Post::author_id.not_in_query(F1Author::query().select(F1Author::id)))
        .with(F1Post::author.with(F1Author::comments.with(F1Comment::post)))
        .first(&tx)
        .await
        .unwrap()
        .expect("first!");
    // `assert_queries_count(0) { assert_nil post.author }`: the loaded accessor reads memory.
    let (is_nil, sql) = capture(async { post.author().is_none() }).await;
    check("L176", &sql.statements.len());
    if !is_nil {
        panic!("post.author is nil");
    }
}

#[tokio::test]
async fn associations__cascaded_eager_loading__test_eager_association_loading_with_missing_first_record() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let posts = F1Post::query()
        .filter(F1Post::id.eq(Id::<F1Post>::new(3)))
        .with(F1Post::author.with(F1Author::comments.with(F1Comment::post)))
        .all(&tx)
        .await
        .unwrap();
    check("L181", &posts.len());
}

#[tokio::test]
async fn associations__cascaded_eager_loading__test_eager_association_loading_with_recursive_cascading_four_levels_has_many_through() {
    let cx = Cx::new(&["vertices", "edges"]).await;
    let tx = cx.tx().await;
    let source = Vertex::query()
        .with(Vertex::sinks.with(Vertex::sinks.with(Vertex::sinks.with(Vertex::sinks))))
        .order_by(Vertex::id)
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    // `assert_queries_count(0)`: four loaded accessors, no statement.
    let (reached, sql) = capture(async { &source.sinks()[0].sinks()[0].sinks()[0] }).await;
    check("L186", &sql.statements.len());
    check("L186", &**reached);
}

#[tokio::test]
async fn associations__cascaded_eager_loading__test_eager_association_loading_with_recursive_cascading_four_levels_has_and_belongs_to_many() {
    // Rails L189: relation-habtm
    if gap("relation-habtm") {
        return;
    }
}

#[tokio::test]
async fn associations__cascaded_eager_loading__test_eager_association_loading_with_cascaded_interdependent_one_level_and_two_levels() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let authors = F1Author::query()
        .with(F1Author::comments)
        .with(F1Author::posts.with(F1Post::categorizations))
        .order_by(F1Author::id)
        .all(&tx)
        .await
        .unwrap();
    check("L197", &authors.len());
    check("L198", &authors[0].comments().len());
    check("L199", &authors[1].comments().len());
    check("L200", &authors[0].posts().len());
    check("L201", &authors[1].posts().len());
    check("L202", &authors[0].posts().iter().map(|p| p.categorizations().len()).sum::<usize>());
}

#[tokio::test]
async fn associations__cascaded_eager_loading__test_preloaded_records_are_not_duplicated() {
    // Rails L205: sti
    if gap("sti") {
        return;
    }
}

#[tokio::test]
async fn associations__cascaded_eager_loading__test_preloading_across_has_one_constrains_loaded_records() {
    // Rails L215: association-scope
    if gap("association-scope") {
        return;
    }
}

#[tokio::test]
async fn associations__cascaded_eager_loading__test_preloading_across_has_one_through_constrains_loaded_records() {
    // Rails L236: association-scope
    if gap("association-scope") {
        return;
    }
}
