// enum_test.rb:895 `enum :status, [..], _instance_methods = false` raises `ArgumentError` ("invalid option(s):
// :_instance_methods"). `#[db_enum]` takes only its storage (`text`, `int`) and `crate`; any other
// option does not compile.

use loco_orm::prelude::*;

#[db_enum(int, _instance_methods = false)]
pub enum BStatus {
    Proposed = 0,
    Written = 1,
    Published = 2,
}

fn main() {}
