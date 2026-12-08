// enum_test.rb:895 `enum :status, [..], _instance_methods = false` raises `ArgumentError` ("invalid option(s):
// :_instance_methods"). `#[db_enum]` has no such option, so no predicate method is generated on the enum: `BStatus::proposed` is the missing item (compare the variant).

use loco_orm::prelude::*;

#[db_enum(int)]
pub enum BStatus {
    Proposed = 0,
    Written = 1,
    Published = 2,
}

fn main() {
    let _ = BStatus::Proposed.proposed();
}

// probe-expects: E0599
