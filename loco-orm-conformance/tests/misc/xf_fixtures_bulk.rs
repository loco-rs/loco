//! `fixtures_test.rb`: `insert_fixtures_set` on PostgreSQL sends a whole set as one multi-statement
//! query (D2531). Rails records these on PostgreSQL; MySQL needs a connection flag for it.
use std::path::PathBuf;

use loco_orm::fixtures::{insert_fixtures_set, FixtureRow, Fixtures};
use loco_orm_conformance::ar::assoc::xo::Computer;
use loco_orm_conformance::oracle::{
    self, check_match, known_gap, rails_skipped, Dialect as TestDialect,
};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::schema::a::Aircraft;
use loco_orm_conformance::schema::b::Bulb;
use loco_orm_conformance::schema::m::Movy;
use loco_orm_conformance::schema::t::TrafficLight;
use loco_orm_conformance::sql::{capture, capture_counted};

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
    // A NULL is sent as text: PostgreSQL refuses it for an integer column before it looks at the constraint.
    // No transaction is open around the call: what the set leaves behind is what a user finds.
    let cx = Cx::isolated(&[]).await;
    if rails_skipped() {
        return;
    }
    let db = cx.db();
    let cols = db.schema().columns("aircraft").await.unwrap();
    let wheels = cols.iter().find(|c| c.name == "wheels_count").unwrap();
    check("L116", &wheels.null);
    let row = |name: &str, wheels: serde_json::Value| -> FixtureRow {
        vec![
            ("name".into(), name.into()),
            ("wheels_count".into(), wheels),
        ]
    };
    let set = [(
        "aircraft",
        vec![
            row("working_aircrafts", 2.into()),
            row("broken_aircrafts", serde_json::Value::Null),
        ],
    )];
    let before = Aircraft::query().count().on(db).await.unwrap();
    let loaded = insert_fixtures_set(db, &set, &[]).await;
    let after = Aircraft::query().count().on(db).await.unwrap();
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
    let us: FixtureRow = vec![
        ("location".into(), "US".into()),
        ("state".into(), serde_json::json!(["NY"])),
        ("long_state".into(), serde_json::json!(["a"])),
    ];
    let set = [("traffic_lights", vec![us])];
    // `open_transactions` is 1 before (L141) and after (L143). Rails' trace records neither line, as both stand inside the
    // `assert_difference`, so they are part of L138: the transaction is open on both sides, and the set, a savepoint of it
    // as in Rails, ends what it begins (`SAVEPOINT`, `RELEASE`).
    let open = || tx.state() == loco_orm::TransactionState::Open;
    let open_before = open();
    let (loaded, _, control) = capture_counted(insert_fixtures_set(&tx, &set, &[])).await;
    loaded.unwrap();
    let held = open_before && open() && control == 2;
    let after = TrafficLight::query().count().on(&tx).await.unwrap();
    check("L138", &if held { after - before } else { -1 });
}
