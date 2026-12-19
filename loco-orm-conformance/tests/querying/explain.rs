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
    Car::filter(Car::name.eq("honda"))
        .all()
        .on(&tx)
        .await
        .unwrap();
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

// ---- `Relation#explain` (unit HY r2, D242) -----------------------------------------------------
//
// `Car.all.explain.count` is the statements `count` ran, each sent as `EXPLAIN`
// (`loco_orm::exec::explain_collected` over a registry that collected them); `Query::explain`
// explains the one statement a plain query sends. Rails reads the statement it expects from a
// `capture_sql { Car.count }.first`, and asserts the explain text starts with `EXPLAIN` and holds it.

use std::future::Future;

use loco_orm::explain_collected;
use loco_orm_conformance::sql::capture;

/// `capture_sql { op }.first` and the explain text of the statements `op` ran.
async fn explained<F, Fut>(cx: &Cx, tx: &Transaction<'_>, op: F) -> (String, String)
where
    F: Fn() -> Fut,
    Fut: IntoFuture,
{
    let (_, sql) = capture(op()).await;
    let registry = Arc::new(ExplainRegistry::new());
    cx.db().collect_explainable(&registry);
    registry.set_collect(true);
    op().await;
    registry.set_collect(false);
    let message = explain_collected(&registry).on(tx).await.unwrap();
    (sql.statements[0].clone(), message)
}

/// `assert_match(/^EXPLAIN/, message)` at `starts`, `assert_match(expected_query, message)` at
/// `holds`.
fn check_explained(starts: &str, holds: &str, expected: &str, message: &str) {
    check_match(starts, message, "^EXPLAIN");
    check_match(holds, message, &regex::escape(expected));
}

#[tokio::test]
async fn explain__test_relation_explain() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Car.where(name: "honda").explain.inspect`.
    let message = Car::filter(Car::name.eq("honda"))
        .explain()
        .on(&tx)
        .await
        .unwrap();
    check_match("L20", &message, "^EXPLAIN");
}

#[tokio::test]
async fn explain__test_relation_explain_with_average() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (expected, message) =
        explained(&cx, &tx, || Car::query().average(Car::id.raw()).on(&tx)).await;
    check_explained("L43", "L44", &expected, &message);
}

#[tokio::test]
async fn explain__test_relation_explain_with_count() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (expected, message) = explained(&cx, &tx, || Car::query().count().on(&tx)).await;
    check_explained("L52", "L53", &expected, &message);
}

#[tokio::test]
async fn explain__test_relation_explain_with_count_and_argument() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Car.count(:id)`: the count of one column.
    let (expected, message) = explained(&cx, &tx, || {
        Car::query().select(count_of(Car::id)).all().on(&tx)
    })
    .await;
    check_explained("L61", "L62", &expected, &message);
}

#[tokio::test]
async fn explain__test_relation_explain_with_minimum() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (expected, message) = explained(&cx, &tx, || Car::query().minimum(Car::id).on(&tx)).await;
    check_explained("L70", "L71", &expected, &message);
}

#[tokio::test]
async fn explain__test_relation_explain_with_maximum() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (expected, message) = explained(&cx, &tx, || Car::query().maximum(Car::id).on(&tx)).await;
    check_explained("L79", "L80", &expected, &message);
}

#[tokio::test]
async fn explain__test_relation_explain_with_sum() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (expected, message) = explained(&cx, &tx, || Car::query().sum(Car::id.raw()).on(&tx)).await;
    check_explained("L88", "L89", &expected, &message);
}

#[tokio::test]
async fn explain__test_relation_explain_with_first() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (expected, message) = explained(&cx, &tx, || Car::query().first().on(&tx)).await;
    check_explained("L97", "L98", &expected, &message);
}

#[tokio::test]
async fn explain__test_relation_explain_with_last() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (expected, message) = explained(&cx, &tx, || Car::query().last().on(&tx)).await;
    check_explained("L106", "L107", &expected, &message);
}

#[tokio::test]
async fn explain__test_relation_explain_with_pluck() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Car.pluck` with no column reads every column, in rows.
    let (expected, message) = explained(&cx, &tx, || Car::query().all().on(&tx)).await;
    check_explained("L115", "L116", &expected, &message);
}

#[tokio::test]
async fn explain__test_relation_explain_with_pluck_with_args() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Car.pluck(:id, :name)`.
    let (expected, message) = explained(&cx, &tx, || {
        Car::query().select((Car::id, Car::name)).all().on(&tx)
    })
    .await;
    check_explained("L124", "L125", &expected, &message);
}
