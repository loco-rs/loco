//! `batches_test.rb` enumerator rows (D3606): Rails' `find_each` / `find_in_batches` / `in_batches`
//! without a block return an Enumerator that has run nothing; `InBatches` is that value (building it
//! sends no statement), `first_n(4)` reads four batches, `each_record` one statement per batch.
use loco_orm_conformance::models::Post;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["posts"];

/// The block of `with_index` ran once for every post, in key order.
async fn every_post_once(seen: &[Id<Post>], tx: &Transaction<'_>) {
    let ids = Post::query().order(Post::id).ids().on(tx).await.unwrap();
    (seen == ids)
        .then_some(())
        .expect("one call for each post, in key order");
}

#[tokio::test]
async fn batches__test_each_should_return_an_enumerator_if_no_block_is_present() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Post.find_each(batch_size: 100000).with_index { .. }`
    let seen = std::cell::RefCell::new(Vec::new());
    let (rows, sql) = capture(
        Post::query()
            .batch_size(100_000)
            .in_batches()
            .each_record(async |post| {
                seen.borrow_mut().push(post.id);
                Ok(())
            })
            .on(&tx),
    )
    .await;
    rows.unwrap();
    every_post_once(&seen.into_inner(), &tx).await;
    check("L34/23:assert_equal", &sql.statements.len());
}

#[tokio::test]
async fn batches__test_each_enumerator_should_execute_one_query_per_batch() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Post.find_each(batch_size: 1).with_index { .. }`: one statement per post, and the empty one.
    let seen = std::cell::RefCell::new(Vec::new());
    let (rows, sql) = capture(
        Post::query()
            .batch_size(1)
            .in_batches()
            .each_record(async |post| {
                seen.borrow_mut().push(post.id);
                Ok(())
            })
            .on(&tx),
    )
    .await;
    rows.unwrap();
    every_post_once(&seen.into_inner(), &tx).await;
    check("L49/23:assert_equal", &sql.statements.len());
}

#[tokio::test]
async fn batches__test_find_in_batches_should_return_an_enumerator() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (batches, sql) =
        capture(async { Post::query().batch_size(1).in_batches().load(true) }).await;
    check("L280/1:assert_equal", &sql.statements.len());
    // `enum.first(4)`: Enumerable#first ignores the block, so four batches and four statements.
    let (read, sql) = capture(batches.first_n(4).on(&tx)).await;
    read.unwrap();
    check("L283/1:assert_equal", &sql.statements.len());
}

#[tokio::test]
async fn batches__test_in_batches_should_return_an_enumerator() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (batches, sql) = capture(async { Post::query().batch_size(1).in_batches() }).await;
    check("L786/1:assert_equal", &sql.statements.len());
    let (read, sql) = capture(batches.first_n(4).on(&tx)).await;
    read.unwrap();
    check("L789/1:assert_equal", &sql.statements.len());
}
