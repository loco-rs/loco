// transactions_test.rb:1417 `transaction.commit; transaction.state.nullify!` clears the state of a
// committed transaction. `Transaction::commit` consumes it; its `TransactionHandle` only reads the
// end state (`TransactionState` is a plain value with no way back to the transaction).

use loco_orm::{Db, TransactionState};

async fn ended(db: &Db) {
    let transaction = db.begin().await.unwrap();
    let handle = transaction.handle();
    transaction.commit().await.unwrap();
    let _: TransactionState = transaction.state();
    let _ = handle;
}

fn main() {}
