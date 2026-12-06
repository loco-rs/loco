//! `relation/mutation_test.rb` (D118): `merge!(select: :foo)` and `merge(-> { select(:foo) })`
//! are Rails' hash and proc spellings of `merge`; both are `na(R03)` and need no port.

//! `relation/mutation_test.rb`.

use loco_orm_conformance::models::Post;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn relation__mutation__test_skip_query_cache() {
    let _cx = Cx::new(&[]).await;
    // `relation.skip_query_cache!; assert relation.skip_query_cache_value`.
    check(
        "L135",
        &Post::query().skip_query_cache().skips_query_cache(),
    );
}
