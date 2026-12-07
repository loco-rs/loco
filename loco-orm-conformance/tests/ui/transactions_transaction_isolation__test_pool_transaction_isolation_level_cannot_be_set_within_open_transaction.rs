// transaction_isolation_test.rb:93 `test_pool_transaction_isolation_level_cannot_be_set_within_open_transaction`: Rails raises
// `ActiveRecord::TransactionIsolationError` (pool default set inside an open transaction). A default belongs to a `Db` handle
// (`Db::with_default_isolation`); a transaction or savepoint is not a `Db`, so it cannot be passed
// where one is needed.
use loco_orm::prelude::*;

fn scoped(db: &Db) -> Result<Db> {
    db.with_default_isolation(Isolation::ReadCommitted)
}

async fn run(db: &Db) -> Result<()> {
    db.transaction::<_, _, Error>(async |tx| {
        scoped(tx)?;
        Ok(())
    })
    .await
}

fn main() {}
