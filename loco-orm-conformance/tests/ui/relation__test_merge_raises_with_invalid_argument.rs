// relation_test.rb:296 `test_merge_raises_with_invalid_argument`: `relation.merge(true)` raises
// `ArgumentError`. `merge` takes a `Query` (D118), so it does not compile.

use loco_orm_conformance::ar::assoc::r1::Post;
use loco_orm_conformance::prelude::*;

fn main() {
    let _ = Post::query().merge(true);
}
