// attribute_test.rb:984 `attribute.not_in(Object.new)` builds a `NotIn` node over a casted random
// object. A list's items are the column's type; a value of another type is not one, so rustc
// rejects it.

use loco_orm::prelude::*;
use loco_orm_conformance::arel::User;

struct RandomObject;

fn main() {
    let _ = User::id.not_in_list([RandomObject]);
}
