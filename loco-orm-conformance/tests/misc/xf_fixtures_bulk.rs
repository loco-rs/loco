//! `fixtures_test.rb`: `insert_fixtures_set` on PostgreSQL sends a whole set as one multi-statement
//! query (D2531). Rails records these on PostgreSQL; MySQL needs a connection flag for it.
use std::path::PathBuf;

use loco_orm::fixtures::Fixtures;
use loco_orm_conformance::ar::assoc::xo::Computer;
use loco_orm_conformance::oracle::{self, check_match, rails_skipped};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::schema::a::Aircraft;
use loco_orm_conformance::schema::b::Bulb;
use loco_orm_conformance::schema::m::Movy;
use loco_orm_conformance::schema::t::TrafficLight;
use loco_orm_conformance::sql::capture;

fn root() -> PathBuf {
    oracle::root().join("tests/fixture_files")
}

#[tokio::test]
async fn fixtures__test_bulk_insert_multiple_table_with_a_multi_statement_query() {
    let cx = Cx::new(&[]).await;
    if rails_skipped() {
        return;
    }
    let tx = cx.tx().await;
    // `create_fixtures("bulbs", "movies", "computers")`.
    let fx = Fixtures::new()
        .table_named::<Bulb>(root(), "bulbs")
        .unwrap()
        .table_named::<Movy>(root(), "movies")
        .unwrap()
        .table_named::<Computer>(root(), "computers")
        .unwrap();
    let (loaded, sql) = capture(fx.load().on(&tx)).await;
    loaded.unwrap();
    let inserts: Vec<&String> = sql
        .statements
        .iter()
        .filter(|s| s.contains("INSERT"))
        .collect();
    check("L109", &inserts.len());
    check_match(
        "L110",
        inserts[0],
        "INSERT INTO \"bulbs\" .*\nINSERT INTO \"movies\" .*\nINSERT INTO \"computers\" .*",
    );
}

#[tokio::test]
async fn fixtures__test_bulk_insert_with_a_multi_statement_query_raises_an_exception_when_any_insert_fails(
) {
    let cx = Cx::new(&[]).await;
    if rails_skipped() {
        return;
    }
    let cols = cx.db().schema().columns("aircraft").await.unwrap();
    let wheels = cols.iter().find(|c| c.name == "wheels_count").unwrap();
    check("L116", &wheels.null);
    let tx = cx.tx().await;
    let before = Aircraft::query().count().on(&tx).await.unwrap();
    let fx = Fixtures::new()
        .table::<Aircraft>(
            "working_aircrafts:\n  name: working_aircrafts\n  wheels_count: 2\n\
             broken_aircrafts:\n  name: broken_aircrafts\n  wheels_count: ~\n",
        )
        .unwrap();
    let sp = tx.begin_savepoint().await.unwrap();
    let loaded = fx.load().on(&sp).await;
    sp.rollback().await.ok();
    let after = Aircraft::query().count().on(&tx).await.unwrap();
    // `assert_raises(NotNullViolation)` inside `assert_no_difference`: the second row breaks the
    // set, and none is written. A different outcome reports a difference of -1.
    let raised = matches!(loaded, Err(loco_orm::Error::NotNullViolation(_)));
    check("L124", &if raised { after - before } else { -1 });
}

#[tokio::test]
async fn fixtures__test_bulk_insert_with_a_multi_statement_query_in_a_nested_transaction() {
    let cx = Cx::new(&[]).await;
    if rails_skipped() {
        return;
    }
    let tx = cx.tx().await;
    let before = TrafficLight::query().count().on(&tx).await.unwrap();
    // `{ "location" => "US", "state" => ["NY"], "long_state" => ["a"] }` inside a transaction.
    let fx = Fixtures::new()
        .table::<TrafficLight>(
            "us:\n  location: US\n  state: '[\"NY\"]'\n  long_state: '[\"a\"]'\n",
        )
        .unwrap();
    fx.load().on(&tx).await.unwrap();
    let after = TrafficLight::query().count().on(&tx).await.unwrap();
    check("L138", &(after - before));
}
