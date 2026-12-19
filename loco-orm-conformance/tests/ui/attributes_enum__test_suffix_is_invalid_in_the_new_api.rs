// enum_test.rb:873 `enum :status, [..], _suffix = true` raises `ArgumentError` ("invalid option(s):
// :_suffix"). `#[db_enum]` has no such option, so no suffixed accessor exists: `BStatus::proposed_status` is the missing item.

use loco_orm::prelude::*;

#[db_enum(int)]
pub enum BStatus {
    Proposed = 0,
    Written = 1,
    Published = 2,
}

fn main() {
    let _ = BStatus::proposed_status;
}

// probe-expects: E0599
