//! `explain_subscriber_test.rb` (unit Z1, D131).
//!
//! Rails' `ExplainRegistry` is a per-thread global that a `sql.active_record`
//! subscriber fills. loco-orm's [`ExplainRegistry`] is a value; `finish` is the
//! subscriber's `finish(nil, nil, payload)` and `Db::collect_explainable` is the
//! subscription. `start` is the test's `setup`.

use std::sync::Arc;

use loco_orm::exec::{ExplainPayload, IGNORED_NAMES};
use loco_orm::{ExplainRegistry, Value};
use loco_orm_conformance::prelude::*;

fn registry() -> Arc<ExplainRegistry> {
    let registry = Arc::new(ExplainRegistry::new());
    registry.reset();
    registry.set_collect(true);
    registry
}

/// The collected pairs with their integer binds (the only kind these rows bind).
fn pairs(r: &ExplainRegistry) -> Vec<(String, Vec<i64>)> {
    r.queries()
        .into_iter()
        .map(|(sql, binds)| {
            let binds = binds
                .into_iter()
                .map(|v| match v {
                    Value::I64(n) => n,
                    other => panic!("unexpected bind {other:?}"),
                })
                .collect();
            (sql, binds)
        })
        .collect()
}

const fn sql_payload<'a>(sql: &'a str, binds: &'a [Value]) -> ExplainPayload<'a> {
    ExplainPayload {
        name: Some("SQL"),
        sql,
        binds,
        failed: false,
    }
}

#[tokio::test]
async fn explain_subscriber__test_collects_nothing_if_the_payload_has_an_exception() {
    let _cx = Cx::new(&[]).await;
    let r = registry();
    // An explainable statement, so that only the failure keeps it out.
    r.finish(&ExplainPayload {
        failed: true,
        ..sql_payload("select 1 from users", &[])
    });
    check("L17", &pairs(&r));
}

#[tokio::test]
async fn explain_subscriber__test_collects_nothing_for_ignored_payloads() {
    let _cx = Cx::new(&[]).await;
    let r = registry();
    for name in IGNORED_NAMES {
        r.finish(&ExplainPayload {
            name: Some(name),
            sql: "select 1",
            binds: &[],
            failed: false,
        });
    }
    check("L24", &pairs(&r));
}

#[tokio::test]
async fn explain_subscriber__test_collects_nothing_if_collect_is_false() {
    let _cx = Cx::new(&[]).await;
    let r = registry();
    r.set_collect(false);
    r.finish(&sql_payload(
        "select 1 from users",
        &[Value::I64(1), Value::I64(2)],
    ));
    check("L30", &pairs(&r));
}

#[tokio::test]
async fn explain_subscriber__test_collects_pairs_of_queries_and_binds() {
    let _cx = Cx::new(&[]).await;
    let r = registry();
    let sql = "select 1 from users";
    let binds = [Value::I64(1), Value::I64(2)];
    r.finish(&sql_payload(sql, &binds));
    let queries = pairs(&r);
    check("L37", &queries.len());
    check("L38", &queries[0].0);
    check("L39", &queries[0].1);
}

#[tokio::test]
async fn explain_subscriber__test_collects_nothing_if_the_statement_is_not_explainable() {
    let _cx = Cx::new(&[]).await;
    let r = registry();
    r.finish(&sql_payload("SHOW max_identifier_length", &[]));
    check("L44", &pairs(&r));
}

#[tokio::test]
async fn explain_subscriber__test_collects_nothing_if_the_statement_is_only_partially_matched() {
    let _cx = Cx::new(&[]).await;
    let r = registry();
    r.finish(&sql_payload("select_db yo_mama", &[]));
    check("L49", &pairs(&r));
}

#[tokio::test]
async fn explain_subscriber__test_collects_cte_queries() {
    let _cx = Cx::new(&[]).await;
    let r = registry();
    r.finish(&sql_payload("with s as (values(3)) select 1 from s", &[]));
    check("L54", &r.queries().len());
}

#[tokio::test]
async fn explain_subscriber__test_collects_queries_starting_with_comment() {
    let _cx = Cx::new(&[]).await;
    let r = registry();
    r.finish(&sql_payload("/* comment */ select 1 from users", &[]));
    check("L59", &r.queries().len());
}
