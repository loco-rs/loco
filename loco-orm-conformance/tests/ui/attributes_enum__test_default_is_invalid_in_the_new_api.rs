// enum_test.rb:851 `enum :status, [..], _default = 2` raises `ArgumentError` ("invalid option(s):
// :_default"). `#[db_enum]` has no such option, so the enum has no default and `BStatus::default()` is the missing item (a default is `#[column(default = ..)]` on the model).

use loco_orm::prelude::*;

#[db_enum(int)]
pub enum BStatus {
    Proposed = 0,
    Written = 1,
    Published = 2,
}

fn main() {
    let _ = BStatus::default();
}

// probe-expects: E0599
