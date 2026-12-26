// relation_test.rb:183 `test_merging_a_hash_with_unknown_keys_raises`: `HashMerger.new(nil, omg: "lol")` raises `ArgumentError` for a key that is not a relation method. A hash of clauses is not an argument of `merge` (D118), so no key can be unknown.

use loco_orm_conformance::ar::assoc::r1::Post;
use loco_orm_conformance::prelude::*;

fn main() {
    let hash = std::collections::HashMap::from([("omg", "lol")]);
    let _ = Post::query().merge(hash);
}
// probe-expects: E0308
