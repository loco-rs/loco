// transactions_test.rb:1399 `transaction.rollback; transaction.state.commit!` marks a rolled-back
// transaction committed. `Transaction::rollback` consumes the transaction, so nothing can commit
// (or otherwise move the state of) a transaction that has ended: its state is what the end left.

use loco_orm::Db;

async fn ended(db: &Db) {
    let transaction = db.begin().await.unwrap();
    transaction.rollback().await.unwrap();
    transaction.commit().await.unwrap();
}

fn main() {}
