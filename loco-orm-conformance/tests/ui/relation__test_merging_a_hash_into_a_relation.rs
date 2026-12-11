// relation_test.rb:171 `test_merging_a_hash_into_a_relation`: `relation.merge(where: {..}, readonly: true)` takes a hash of clauses. `merge` takes a `Query` (D118), so a hash is not an argument; the same clauses are `merge(Post::filter(..).readonly())`.

use loco_orm_conformance::ar::assoc::r1::Post;
use loco_orm_conformance::prelude::*;

fn main() {
    let hash = std::collections::HashMap::from([("where", "name")]);
    let _ = Post::query().merge(hash);
}
// probe-expects: E0308
