// arel/select_manager_test.rb:633 / :642, update_manager_test.rb:122: `manager.from Nodes::InnerJoin.new(aliaz, table[:id].eq(aliaz[:id]))` builds a join
// that Arel prints with its condition written bare, with no `ON`. A typed join always carries its `ON`:
// `join(..)` takes the relation that gives it, so a query handed to it in place of one does not type-check.

use loco_orm::prelude::*;
use loco_orm_conformance::arel::User;

fn main() {
    let _ = User::query().join(User::query());
}
