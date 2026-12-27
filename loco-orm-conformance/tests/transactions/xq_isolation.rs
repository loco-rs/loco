//! `transaction_isolation_test.rb` `current_transaction.isolation returns nil when no transaction`
//! (D3610), both classes (SQLite's unsupported-isolation class, PostgreSQL's): outside a transaction
//! `Executor::transaction_isolation` is `None`.
use loco_orm_conformance::oracle::rails_skipped;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn transaction_isolation__test_current_transaction_isolation_returns_nil_when_no_transaction()
{
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    check("L19", &cx.db().transaction_isolation());
}

#[tokio::test]
async fn transaction_isolation__test_current_transaction_isolation_returns_nil_when_no_transaction_2(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    check("L272", &cx.db().transaction_isolation());
}
