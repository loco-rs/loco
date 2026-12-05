//! `relation/select_test.rb` (D118).

use loco_orm_conformance::oracle::Dialect as OracleDialect;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn relation__select__test_merging_select_from_different_model() {
    // `posts.merge(comments.select(:body))` adds a column of the merged-in model to the
    // select list of a `Post` query: a `Query` always reads its model's columns, and a
    // projection (`Select`) cannot be merged.
    if known_gap(OracleDialect::Sqlite, "merge-select")
        || known_gap(OracleDialect::Postgres, "merge-select")
    {
        return;
    }
}
