// select_manager_test.rb:495 `relation.create_insert`: a SelectManager hands out the InsertManager of its table.
// A query is not converted into an insert statement (inserts are built from values, SPEC §6.1), so naming the
// conversion does not compile.

use loco_orm::prelude::*;
use loco_orm_conformance::arel::User;

fn main() {
    let _ = User::query().create_insert();
}
// probe-expects: E0599
