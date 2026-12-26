// quoting_test.rb:248 `type_cast(1.hour)` raises `TypeError: can't cast ActiveSupport::Duration`.
// A duration is no value a statement can bind, whatever the column.

use loco_orm::prelude::*;

async fn bind(db: &Db) -> Result<u64> {
    let one_hour = std::time::Duration::from_secs(3600);
    loco_orm::raw::execute("SELECT $1").bind(one_hour).run().on(db).await
}

fn main() {}
