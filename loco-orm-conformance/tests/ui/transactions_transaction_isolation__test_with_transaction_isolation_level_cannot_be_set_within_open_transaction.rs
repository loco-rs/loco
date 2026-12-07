// transaction_isolation_test.rb:168 `test_with_transaction_isolation_level_cannot_be_set_within_open_transaction`: Rails raises
// `ActiveRecord::TransactionIsolationError` (global default set inside an open transaction). Same: no method of a transaction sets a default.
use loco_orm::prelude::*;

async fn run(db: &Db) -> Result<()> {
    db.transaction::<_, _, Error>(async |tx| {
        tx.with_default_isolation(Isolation::RepeatableRead)?;
        Ok(())
    })
    .await
}

fn main() {}
