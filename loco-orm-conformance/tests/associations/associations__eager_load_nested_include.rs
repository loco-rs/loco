//! `associations/eager_load_nested_include_test.rb` (unit HY, D242): both rows are gap stubs.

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
    // `Author.includes(posts: :comments, categorizations: :category, author_favorites:
    // :favorite_author)` ordered by `categories.name`: no model set holds all six relations; it
    // is a model set to write, not a missing feature.
    if gap("assoc-fixture-models") {
        return;
    }
    unreachable!("known gap: assoc-fixture-models");
}
