// transactions_test.rb:870 `Topic.transaction nested: true do end` raises `ArgumentError`
// (`unknown keyword: :nested`). The options of a block are the methods of `TxOptions`, and it has
// no `nested`.

use loco_orm::TxOptions;
use loco_orm_conformance::prelude::*;

async fn run(db: &Db) -> Result<()> {
    db.transaction_with(
        TxOptions::new().nested(true),
        async |_tx| Ok::<(), Error>(()),
    )
    .await
}

fn main() {}
// probe-expects: E0599
