// transaction_isolation_test.rb:178 `test_with_transaction_isolation_level_cannot_be_changed_within_the_block`: Rails raises
// `ActiveRecord::TransactionIsolationError` (default changed inside a nested block). Same, on a savepoint.
use loco_orm::prelude::*;

async fn run(db: &Db) -> Result<()> {
    db.transaction::<_, _, Error>(async |tx| {
        tx.transaction::<_, _, Error>(async |sp| {
            sp.with_default_isolation(Isolation::Serializable)?;
            Ok(())
        })
        .await
    })
    .await
}

fn main() {}
