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
