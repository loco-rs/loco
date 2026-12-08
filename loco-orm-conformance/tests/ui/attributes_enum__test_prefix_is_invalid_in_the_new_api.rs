// enum_test.rb:862 `enum :status, [..], _prefix = true` raises `ArgumentError` ("invalid option(s):
// :_prefix"). `#[db_enum]` has no such option, so no prefixed accessor exists: `BStatus::status_proposed` is the missing item.

use loco_orm::prelude::*;

#[db_enum(int)]
pub enum BStatus {
    Proposed = 0,
    Written = 1,
    Published = 2,
}

fn main() {
    let _ = BStatus::status_proposed;
}

// probe-expects: E0599
