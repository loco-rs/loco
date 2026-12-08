//! `explain_test.rb` (unit DT, D235): the statements a block ran, collected for `EXPLAIN`.
//!
//! `ActiveRecord::Base.collecting_queries_for_explain { .. }` is an [`ExplainRegistry`] attached to
//! the `Db` with `collect_explainable` and switched on for the block: the registry is a value, not
//! a per-thread global (SPEC §7.8).

use std::sync::Arc;

use loco_orm::ExplainRegistry;
use loco_orm_conformance::models::Car;
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::sql::Sql;

/// `fixtures :cars` (`explain_test.rb:6`).
const FIXTURES: &[&str] = &["cars"];

#[tokio::test]
async fn explain__test_collecting_queries_for_explain() {
    let cx = Cx::new(FIXTURES).await;
    let registry = Arc::new(ExplainRegistry::new());
    cx.db().collect_explainable(&registry);
    let tx = cx.tx().await;
    registry.set_collect(true);
    Car::filter(Car::name.eq("honda")).all(&tx).await.unwrap();
    registry.set_collect(false);
    let queries = registry.queries();
    let (sql, binds) = queries[0].clone();
    check_sql(
        "L29",
        &Sql {
            statements: vec![sql],
            binds: vec![binds.clone()],
        },
    );
    check("L31", &binds.len());
    check(
        "L32",
        &binds.last().and_then(|bind| match bind {
            loco_orm::Value::Text(text) => Some(text.clone()),
            _ => None,
        }),
    );
}

// ---- unit HY (D242): `Relation#explain` rows (gap until ported) ----
use loco_orm_conformance::oracle::Dialect as OracleDialect;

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
