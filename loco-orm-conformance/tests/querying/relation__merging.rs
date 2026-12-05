//! `relation/merging_test.rb`.

use loco_orm_conformance::oracle::Dialect as OracleDialect;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn relation__merging__test_relation_merging_with_skip_query_cache() {
    // `Post.all.merge(Post.all.skip_query_cache!)`: relation `merge` is not built (unit R1).
    if known_gap(OracleDialect::Sqlite, "query-cache-merge")
        || known_gap(OracleDialect::Postgres, "query-cache-merge")
    {
        return;
    }
}
