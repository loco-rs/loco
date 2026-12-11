// relation_test.rb:216 `test_merging_a_hash_interpolates_conditions`: `relation.merge!(where: ["foo = ?", "bar"])` sanitizes the array. `merge` takes a `Query` (D118); the condition is written `merge(Post::filter(raw::condition("foo = ?").bind(..)))`.

use loco_orm_conformance::ar::assoc::r1::Post;
use loco_orm_conformance::prelude::*;

fn main() {
    let hash = std::collections::HashMap::from([("where", vec!["foo = ?", "bar"])]);
    let _ = Post::query().merge(hash);
}
// probe-expects: E0308
