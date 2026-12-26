// select_manager_test.rb:626 `manager.outer_join(nil)` is a no-op in Arel. A join takes the relation it joins and there is no "nothing" to
// pass in its place: a join with no argument does not compile (its error names the missing argument, which
// does not change when relations are added).

use loco_orm::prelude::*;
use loco_orm_conformance::arel::User;

fn main() {
    let _ = User::query().left_joins();
}
