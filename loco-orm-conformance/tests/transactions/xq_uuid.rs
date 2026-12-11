//! `transactions_test.rb` transaction-uuid rows (D3608): `Transaction::uuid` (Rails
//! `Transaction#uuid`) is a v4 UUID made when first asked for and the same afterwards;
//! `Executor::transaction_uuid` reads it, and is `None` outside a transaction (Rails'
//! `NULL_TRANSACTION.uuid` is `nil`).
use loco_orm_conformance::oracle::{check_match, check_passes};
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn transactions__test_the_uuid_for_regular_transactions_is_generated_and_memoized() {
    let cx = Cx::new(&[]).await;
    let tx = cx.db().begin().await.unwrap();
    let uuid = tx.transaction_uuid().unwrap();
    check_match(
        "L1657",
        &uuid,
        r"\A[[:xdigit:]]{8}-(?:[[:xdigit:]]{4}-){3}[[:xdigit:]]{12}\z",
    );
    check_passes(
        "L1658",
        tx.uuid() == uuid && tx.transaction_uuid().as_deref() == Some(uuid.as_str()),
    );
    tx.rollback().await.unwrap();
}

#[tokio::test]
async fn transactions__test_the_uuid_for_null_transactions_is_nil() {
    let cx = Cx::new(&[]).await;
    check("L1664", &cx.db().transaction_uuid());
}

/// `Topic.transaction { assert_nil transaction.instance_variable_get(:@uuid) }`: nothing makes the
/// UUID before it is asked for (`Transaction::uuid_if_computed`).
#[tokio::test]
async fn transactions__test_the_uuid_is_lazily_computed() {
    let cx = Cx::new(&[]).await;
    let tx = cx.db().begin().await.unwrap();
    check("L1649", &tx.uuid_if_computed());
    tx.rollback().await.unwrap();
}
