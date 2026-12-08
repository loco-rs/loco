// enum_test.rb:862 `enum :status, [..], _prefix = true` raises `ArgumentError` ("invalid option(s):
// :_prefix"). `#[db_enum]` takes only its storage (`text`, `int`) and `crate`; any other
// option does not compile.

use loco_orm::prelude::*;

#[db_enum(int, _prefix = true)]
pub enum BStatus {
    Proposed = 0,
    Written = 1,
    Published = 2,
}

fn main() {}
