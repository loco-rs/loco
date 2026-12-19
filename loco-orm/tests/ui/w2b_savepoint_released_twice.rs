use loco_orm::prelude::*;

// Rails: releasing a savepoint twice raises `StatementInvalid`. The guard is consumed by
// `release`, so the second release does not compile.
async fn case(db: &Db) -> Result<()> {
    db.transaction(async |tx| {
        let first = tx.savepoint("first").await?;
        first.release().await?;
        first.release().await
    })
    .await
}

fn main() {}
