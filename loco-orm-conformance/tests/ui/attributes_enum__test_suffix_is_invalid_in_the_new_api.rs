// enum_test.rb:873 `enum :status, [..], _suffix = true` raises `ArgumentError` ("invalid option(s):
// :_suffix"). `#[db_enum]` takes only its storage (`text`, `int`) and `crate`; any other
// option does not compile.

use loco_orm::prelude::*;

#[db_enum(int, _suffix = true)]
pub enum BStatus {
    Proposed = 0,
    Written = 1,
    Published = 2,
}

fn main() {}
