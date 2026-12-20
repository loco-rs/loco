//! `batches_test.rb`.

use loco_orm_conformance::models::Post;
use loco_orm_conformance::oracle::check_holds;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["posts", "subscribers", "developers"];

/// `batch.map! { not_a_post }` inside `find_in_batches(batch_size: 1)`: replacing a yielded batch
/// must not disturb the walk. The closure owns its batch, so it is replaced and the walk goes on.
#[tokio::test]
async fn batches__test_find_in_batches_should_not_use_records_after_yielding_them_in_case_original_array_is_modified(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let walked = Post::query()
        .batch_size(1)
        .find_in_batches(async |batch| {
            #[allow(
                clippy::collection_is_never_read,
                reason = "the port clears the batch it was handed; nothing reads it back"
            )]
            let mut batch = batch;
            batch.clear();
            Ok(())
        })
        .on(&tx)
        .await;
    check_holds("L189", walked.is_ok());
}
