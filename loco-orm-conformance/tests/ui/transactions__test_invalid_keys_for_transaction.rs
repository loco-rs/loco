// transactions_test.rb:870 `Topic.transaction nested: true do end` raises `ArgumentError`
// (unknown transaction option). `Db::transaction` takes the block and nothing else, so an option
// argument is a wrong argument count.

use loco_orm_conformance::prelude::*;

async fn run(db: &Db) -> Result<()> {
    db.transaction(true, async |_tx| Ok::<(), Error>(())).await
}

fn main() {}
