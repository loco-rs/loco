// enum_test.rb:884 `enum :status, [..], _scopes = false` raises `ArgumentError` ("invalid option(s):
// :_scopes"). `#[db_enum]` takes only its storage (`text`, `int`) and `crate`; any other
// option does not compile.

use loco_orm::prelude::*;

#[db_enum(int, _scopes = false)]
pub enum BStatus {
    Proposed = 0,
    Written = 1,
    Published = 2,
}

fn main() {}
