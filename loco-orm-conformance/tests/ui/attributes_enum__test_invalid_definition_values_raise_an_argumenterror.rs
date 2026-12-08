// enum_test.rb:441 `enum :status, [proposed: 1, ..]` and the other malformed declarations raise
// `ArgumentError` ("must only contain symbols or strings"). An integer enum is a unit enum whose
// every variant names its stored integer as a literal; a variant without one does not compile.

use loco_orm::prelude::*;

#[db_enum(int)]
pub enum BStatus {
    Proposed,
    Written = 1,
}

fn main() {}
