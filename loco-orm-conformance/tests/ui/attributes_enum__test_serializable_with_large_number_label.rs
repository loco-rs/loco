// enum_test.rb:1026 `enum :status, ["9223372036854775808", "-9223372036854775809"]`: `serializable?`
// is true for the label and false for the number itself. An enum's stored value is an `i32`, so the
// number beyond range cannot be passed where a value is taken: rustc rejects the literal.

use loco_orm::prelude::*;
use loco_orm::types::DbIntEnum;

#[db_enum(int)]
pub enum BStatus {
    Proposed = 0,
    Written = 1,
}

fn main() {
    let _ = BStatus::from_int(9223372036854775808);
}
