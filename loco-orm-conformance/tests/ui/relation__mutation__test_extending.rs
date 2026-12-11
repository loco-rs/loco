// relation/mutation_test.rb:39 `test_extending!`: `relation.extending!(mod)` mixes a runtime `Module` into the relation (`extending_values`, `relation.is_a?(mod)`). A query is a typed value: its extension is a trait implemented for `Query<M, ..>`, written in the crate, not mixed in per relation, so there is no `extending`.

use loco_orm_conformance::ar::assoc::r1::Post;
use loco_orm_conformance::prelude::*;

fn main() {
    let _ = Post::query().extending(());
}
// probe-expects: E0599
