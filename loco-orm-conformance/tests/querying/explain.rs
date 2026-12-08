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
