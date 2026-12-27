// deprecation_test.rb:101 `Deprecation.backtrace = 1` is stored as `true` and `nil` as `false`. The flag is a
// `bool`: a number or nothing is not accepted, so there is nothing to normalise.

use loco_orm::{DeprecatedAssociations, DeprecationMode};

fn bad() -> DeprecatedAssociations {
    DeprecatedAssociations::mode(DeprecationMode::Warn).backtrace(1)
}

fn main() {}

