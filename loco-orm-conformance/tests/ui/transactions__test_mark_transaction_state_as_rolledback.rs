// transactions_test.rb:1408 `transaction.commit; transaction.state.rollback!` marks a committed
// transaction rolled back. `Transaction::commit` consumes the transaction, so nothing can roll back
// (or otherwise move the state of) a transaction that has ended.

use loco_orm::Db;

async fn ended(db: &Db) {
    let transaction = db.begin().await.unwrap();
    transaction.commit().await.unwrap();
    transaction.rollback().await.unwrap();
}

fn main() {}
