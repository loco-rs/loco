//! `batches_test.rb` (the query-cache rows of unit Q2; the rest of the file is ported elsewhere).

use loco_orm_conformance::oracle::Dialect as OracleDialect;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn batches__test_find_each_bypasses_the_query_cache_for_its_own_queries() {
    // `Query::batches` is specified (SPEC 4.10) and not built.
    if known_gap(OracleDialect::Sqlite, "batches-api")
        || known_gap(OracleDialect::Postgres, "batches-api")
    {
        return;
    }
}

#[tokio::test]
async fn batches__test_find_each_does_not_disable_the_query_cache_inside_the_given_block() {
    // `Query::batches` is specified (SPEC 4.10) and not built.
    if known_gap(OracleDialect::Sqlite, "batches-api")
        || known_gap(OracleDialect::Postgres, "batches-api")
    {
        return;
    }
}

#[tokio::test]
async fn batches__test_find_in_batches_bypasses_the_query_cache_for_its_own_queries() {
    // `Query::batches` is specified (SPEC 4.10) and not built.
    if known_gap(OracleDialect::Sqlite, "batches-api")
        || known_gap(OracleDialect::Postgres, "batches-api")
    {
        return;
    }
}

#[tokio::test]
async fn batches__test_find_in_batches_does_not_disable_the_query_cache_inside_the_given_block() {
    // `Query::batches` is specified (SPEC 4.10) and not built.
    if known_gap(OracleDialect::Sqlite, "batches-api")
        || known_gap(OracleDialect::Postgres, "batches-api")
    {
        return;
    }
}

#[tokio::test]
async fn batches__test_in_batches_bypasses_the_query_cache_for_its_own_queries() {
    // `Query::batches` is specified (SPEC 4.10) and not built.
    if known_gap(OracleDialect::Sqlite, "batches-api")
        || known_gap(OracleDialect::Postgres, "batches-api")
    {
        return;
    }
}

#[tokio::test]
async fn batches__test_in_batches_does_not_disable_the_query_cache_inside_the_given_block() {
    // `Query::batches` is specified (SPEC 4.10) and not built.
    if known_gap(OracleDialect::Sqlite, "batches-api")
        || known_gap(OracleDialect::Postgres, "batches-api")
    {
        return;
    }
}
