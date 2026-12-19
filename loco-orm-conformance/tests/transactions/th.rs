//! D624: `transactions_test.rb` rows that were `na(R07)` (threads). A Rails thread is a tokio task
//! with a transaction of its own; the connection pool hands each one its own connection.

use loco_orm_conformance::fixtures::topics;
use loco_orm_conformance::models::Topic;
use loco_orm_conformance::prelude::*;

/// `topic.approved = !topic.approved?; topic.save!` inside `Topic.transaction`.
async fn flip(tx: &impl Primary) -> Result<bool> {
    let topic = Topic::find(Id::new(topics::FIRST)).on(tx).await?;
    let flipped = topic.approved != Some(true);
    Topic::find(Id::new(topics::FIRST))
        .on(tx)
        .await?
        .change()
        .set(Topic::approved, flipped)
        .update()
        .on(tx)
        .await?;
    Ok(true)
}

#[tokio::test]
async fn transactions__test_transaction_per_thread() {
    if rails_skipped() {
        return;
    }
    // Real commits from several connections: a database of its own, not the fixture transaction.
    let cx = Cx::isolated(&["topics"]).await;
    let mut workers = Vec::new();
    for _ in 0..3 {
        let db = cx.db().clone();
        workers.push(tokio::spawn(async move {
            db.transaction::<_, _, Error>(async |tx| Ok((flip(tx).await?, flip(tx).await?)))
                .await
        }));
    }
    for worker in workers {
        let (first, second) = worker.await.unwrap().unwrap();
        check("L1681", &first);
        check("L1683", &second);
    }
}
