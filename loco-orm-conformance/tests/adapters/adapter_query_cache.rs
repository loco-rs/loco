//! `adapter_test.rb` `AdapterTestWithoutTransaction`, the query-cache row (`na(R13)` re-triaged to
//! `port`): a write sent through a cached handle clears its cache, so the next count sees the row.
use loco_orm::raw;
use loco_orm_conformance::models::Post;
use loco_orm_conformance::oracle::rails_skipped;
use loco_orm_conformance::prelude::*;

/// `fixtures :posts, :authors, :author_addresses` (`adapter_test.rb:444`).
const FIXTURES: &[&str] = &["posts", "authors", "author_addresses"];

#[tokio::test]
async fn adapter__test_create_with_query_cache() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `@connection.enable_query_cache!`
    let cache = Cached::new(&tx);
    let _count = Post::query().count().on(&cache).await.unwrap_or(-1);
    raw::execute("INSERT INTO posts(title, body) VALUES ('', '')")
        .run()
        .on(&cache)
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    // `assert_equal count + 1, Post.count`: the second count is a fresh read, not the cached one.
    let after = Post::query().count().on(&cache).await.unwrap_or(-1);
    check("L460", &after);
}
