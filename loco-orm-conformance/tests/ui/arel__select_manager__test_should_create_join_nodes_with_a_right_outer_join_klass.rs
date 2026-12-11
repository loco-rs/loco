// select_manager_test.rb:525 `create_join "foo", "bar", Arel::Nodes::RightOuterJoin`: Arel's join node holds any two operands, strings included. A join's
// right side is a typed table and its condition a typed condition; a string is neither.

use loco_orm::prelude::*;
use loco_orm_conformance::arel::{User, Users2};

fn main() {
    let _ = User::query().right_join_as::<Users2, _, _>("foo");
}
