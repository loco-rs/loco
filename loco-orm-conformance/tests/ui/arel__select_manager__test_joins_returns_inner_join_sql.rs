// arel/select_manager_test.rb:633 / :642, update_manager_test.rb:122: `manager.from Nodes::InnerJoin.new(aliaz, table[:id].eq(aliaz[:id]))` builds a join
// that Arel prints with its condition written bare, with no `ON`. A typed join always carries its `ON`:
// `join(..)` takes the relation that gives it, so a join with nothing to join through does not compile (its error names the
// missing argument, which does not change when relations are added).

use loco_orm::prelude::*;
use loco_orm_conformance::arel::User;

fn main() {
    let _ = User::query().joins();
}
