// select_manager_test.rb:487 `relation.create_and ["foo", "bar", "baz"]`: Arel's And node holds any children, strings
// included. A conjunction is made of typed conditions; a string is not one.

use loco_orm::prelude::*;
use loco_orm_conformance::arel::User;

fn main() {
    let _ = Cond::<User>::all_of(["foo", "bar", "baz"]);
}
