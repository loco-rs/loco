// relation/mutation_test.rb:50 `test_extending!_with_empty_args`: `relation.extending!` with no module. There is no `extending` on a query (a runtime mixin has no typed counterpart; an extension is a trait).

use loco_orm_conformance::ar::assoc::r1::Post;
use loco_orm_conformance::prelude::*;

fn main() {
    let _ = Post::query().extending(());
}
// probe-expects: E0599
