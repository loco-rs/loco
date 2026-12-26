// enum_test.rb:441 malformed declarations raise `ArgumentError`: `enum :status` and `enum :status, []` ("must not be
// empty"), `[proposed: 1, ..]` ("must only contain symbols or strings"), `{ proposed: Object.new }` ("must be only
// booleans, integers, ..") and `Object.new` ("must be either a non-empty hash or an array"). `#[db_enum]` refuses the
// same at compile time. A blank name (`["active", ""]`) is no identifier: Rust has no syntax for it.

use loco_orm::prelude::*;

#[db_enum(int)]
pub enum Empty {}

#[db_enum(int)]
pub enum NoValue {
    Proposed,
    Written = 1,
}

#[db_enum(int)]
pub enum NestedHash {
    Status { proposed: i32, written: i32 },
}

#[db_enum(int)]
pub enum ObjectValue {
    Proposed = Vec::<i32>::new(),
    Active = 1,
}

#[db_enum(int)]
pub struct NotAnEnum;

fn main() {}
