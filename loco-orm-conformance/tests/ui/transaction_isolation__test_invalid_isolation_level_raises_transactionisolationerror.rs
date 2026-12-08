// transaction_isolation_test.rb:350 `test_invalid_isolation_level_raises_TransactionIsolationError`: Rails raises
// `ActiveRecord::TransactionIsolationError` (`isolation: :unknown_level`). `Isolation` is a closed enum: a level that does not exist is a compile error.
use loco_orm::prelude::*;

async fn run(db: &Db) -> Result<()> {
    db.transaction_with(TxOptions::new().isolation(Isolation::UnknownLevel), async |_| {
        Ok::<_, Error>(())
    })
    .await
}

fn main() {}
