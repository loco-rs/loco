// enum_test.rb:851 `enum :status, [..], _default = 2` raises `ArgumentError` ("invalid option(s):
// :_default"). `#[db_enum]` takes only its storage (`text`, `int`) and `crate`; any other
// option does not compile.

use loco_orm::prelude::*;

#[db_enum(int, _default = 2)]
pub enum BStatus {
    Proposed = 0,
    Written = 1,
    Published = 2,
}

fn main() {}
