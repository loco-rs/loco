//! `explain_test.rb` (unit HY, D242).
//!
//! Every row calls `Relation#explain` (`Car.where(..).explain`, `Car.all.explain.count`, ..), which
//! prefixes the statement with `EXPLAIN` and runs it. `Query::explain` is not in this base (it is
//! built by unit BX, D236), so each row is a gap stub until that unit lands; the port then needs
//! the `EXPLAIN` text on both dialects through the oracle.

use loco_orm_conformance::oracle::Dialect as OracleDialect;
use loco_orm_conformance::prelude::*;

/// A gap on both dialects.
fn gap(slug: &str) -> bool {
    known_gap(OracleDialect::Sqlite, slug) || known_gap(OracleDialect::Postgres, slug)
}

#[tokio::test]
async fn explain__test_relation_explain() {
    if gap("explain") {
        return;
    }
    unreachable!("known gap: explain");
}

#[tokio::test]
async fn explain__test_relation_explain_with_average() {
    if gap("explain") {
        return;
    }
    unreachable!("known gap: explain");
}

#[tokio::test]
async fn explain__test_relation_explain_with_count() {
    if gap("explain") {
        return;
    }
    unreachable!("known gap: explain");
}

#[tokio::test]
async fn explain__test_relation_explain_with_count_and_argument() {
    if gap("explain") {
        return;
    }
    unreachable!("known gap: explain");
}

#[tokio::test]
async fn explain__test_relation_explain_with_minimum() {
    if gap("explain") {
        return;
    }
    unreachable!("known gap: explain");
}

#[tokio::test]
async fn explain__test_relation_explain_with_maximum() {
    if gap("explain") {
        return;
    }
    unreachable!("known gap: explain");
}

#[tokio::test]
async fn explain__test_relation_explain_with_sum() {
    if gap("explain") {
        return;
    }
    unreachable!("known gap: explain");
}

#[tokio::test]
async fn explain__test_relation_explain_with_first() {
    if gap("explain") {
        return;
    }
    unreachable!("known gap: explain");
}

#[tokio::test]
async fn explain__test_relation_explain_with_last() {
    if gap("explain") {
        return;
    }
    unreachable!("known gap: explain");
}

#[tokio::test]
async fn explain__test_relation_explain_with_pluck() {
    if gap("explain") {
        return;
    }
    unreachable!("known gap: explain");
}

#[tokio::test]
async fn explain__test_relation_explain_with_pluck_with_args() {
    if gap("explain") {
        return;
    }
    unreachable!("known gap: explain");
}
