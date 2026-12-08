//! `associations/eager_load_nested_include_test.rb` (unit HY, D242): the missing-data row is ported; the polymorphic include row is a gap.

use loco_orm_conformance::oracle::Dialect as OracleDialect;
use loco_orm_conformance::prelude::*;

/// A gap on both dialects.
fn gap(slug: &str) -> bool {
    known_gap(OracleDialect::Sqlite, slug) || known_gap(OracleDialect::Postgres, slug)
}

#[tokio::test]
async fn associations__eager_load_nested_include__test_include_query() {
    // `ShapeExpression.includes(:shape, { paint: :non_poly })`: the nested include sits under a
    // polymorphic `belongs_to` (`paint`), and a morph preload loads one level.
    if gap("morph-nested-preload") {
        return;
    }
    unreachable!("known gap: morph-nested-preload");
}

#[tokio::test]
async fn associations__eager_load_nested_include__test_missing_data_in_a_nested_include_should_not_cause_errors_when_constructing_objects(
) {
    use loco_orm_conformance::ar::assoc::hy::{
        NiAuthor, NiAuthorFavorite, NiCategorization, NiCategory, NiComment, NiPost,
    };
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `Author.create!(name: "Davey McDave")`, a post, a comment, and a categorization of the
    // post by the author under the first category; the author has no `author_favorites`.
    let author = NiAuthor::new()
        .name("Davey McDave")
        .create(&tx)
        .await
        .unwrap();
    let post = NiPost::new()
        .author_id(author.id)
        .title("Davey Speaks")
        .body("Expressive wordage")
        .create(&tx)
        .await
        .unwrap();
    NiComment::new()
        .post_id(post.id)
        .body("Inflammatory doublespeak")
        .create(&tx)
        .await
        .unwrap();
    let category = NiCategory::query()
        .order_by(NiCategory::id)
        .first(&tx)
        .await
        .unwrap();
    NiCategorization::new()
        .post_id(post.id)
        .author_id(author.id)
        .category_id(category.map(|c| c.id))
        .create(&tx)
        .await
        .unwrap();
    let authors = NiAuthor::query()
        .filter(NiAuthor::name.eq("Davey McDave"))
        .eager_load(NiAuthor::posts.with(NiPost::comments))
        .eager_load(NiAuthor::categorizations.with(NiCategorization::category))
        .eager_load(NiAuthor::author_favorites.with(NiAuthorFavorite::favorite_author))
        // Rails orders by `categories.name`, a nested-include table; the query scope offers only
        // the top level, and the one author makes any order the same.
        .order_by(NiAuthor::id)
        .all(&tx)
        .await
        .unwrap();
    let plain: Vec<&NiAuthor> = authors.iter().map(|a| &**a).collect();
    check("L121", &plain);
}
