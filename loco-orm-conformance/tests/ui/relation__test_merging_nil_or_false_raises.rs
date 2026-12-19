// relation_test.rb:187 `test_merging_nil_or_false_raises`: `relation.merge(nil)` and
// `relation.merge(false)` raise `ArgumentError`. `merge` takes a `Query` (D118), so neither
// compiles.

use loco_orm_conformance::ar::assoc::r1::Post;
use loco_orm_conformance::prelude::*;

fn main() {
    let _ = Post::query().merge(false);
}
