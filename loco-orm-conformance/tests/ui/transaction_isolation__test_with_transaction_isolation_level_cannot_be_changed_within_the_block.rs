// transaction_isolation_test.rb:178 `test_with_transaction_isolation_level_cannot_be_changed_within_the_block`: Rails raises
// `ActiveRecord::TransactionIsolationError` (default changed inside a nested block). A default belongs to a `Db` handle
// (`Db::with_default_isolation`); a transaction or savepoint is not a `Db`, so it cannot be passed
// where one is needed.
use loco_orm::prelude::*;

fn scoped(db: &Db) -> Result<Db> {
    db.with_default_isolation(Isolation::ReadCommitted)
}

async fn run(db: &Db) -> Result<()> {
    db.transaction::<_, _, Error>(async |tx| {
        tx.transaction::<_, _, Error>(async |sp| {
            scoped(sp)?;
            Ok(())
        })
        .await
    })
    .await
}

fn main() {}
