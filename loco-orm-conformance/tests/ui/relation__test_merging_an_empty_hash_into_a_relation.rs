// relation_test.rb:179 `test_merging_an_empty_hash_into_a_relation`: `relation.merge({})`. `merge` takes a `Query` (D118); an empty hash is not one.

use loco_orm_conformance::ar::assoc::r1::Post;
use loco_orm_conformance::prelude::*;

fn main() {
    let hash: std::collections::HashMap<&str, &str> = std::collections::HashMap::new();
    let _ = Post::query().merge(hash);
}
// probe-expects: E0308
