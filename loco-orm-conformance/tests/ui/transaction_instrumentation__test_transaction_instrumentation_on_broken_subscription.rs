// transaction_instrumentation_test.rb:437 a `transaction.active_record` subscriber that raises: the error
// comes out of the transaction block. `Db::on_transaction` takes `Fn(&TransactionEvent)` returning `()`: a
// subscriber observes, it has no error channel into the transaction, so a subscriber that fails (returns
// `Err`) is not accepted.

use loco_orm::Db;

fn subscribe(db: &Db) {
    db.on_transaction(|_event| Err::<(), String>("broken subscriber".to_owned()));
}

fn main() {}
