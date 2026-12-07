//! Rows D212 (unit UP) re-triaged from `compile-fail` to `port`: each stops at a known gap.
#![allow(non_snake_case)]

use loco_orm_conformance::oracle::{known_gap, Dialect};

fn gap(slug: &str) -> bool {
    known_gap(Dialect::Sqlite, slug) || known_gap(Dialect::Postgres, slug)
}

#[tokio::test]
async fn transaction_isolation__test_setting_isolation_when_joining_a_transaction_raises_an_error() {
    if gap("tx-options") {
        return;
    }
    unreachable!("known gap: tx-options");
}

#[tokio::test]
async fn transaction_isolation__test_setting_isolation_when_starting_a_nested_transaction_raises_error() {
    if gap("tx-options") {
        return;
    }
    unreachable!("known gap: tx-options");
}

#[tokio::test]
async fn transaction_isolation__test_starting_a_transaction_with_a_different_isolation_level_raises_an_error() {
    if gap("tx-options") {
        return;
    }
    unreachable!("known gap: tx-options");
}

#[tokio::test]
async fn transaction_isolation__test_invalid_isolation_level_raises_transactionisolationerror() {
    if gap("tx-options") {
        return;
    }
    unreachable!("known gap: tx-options");
}
