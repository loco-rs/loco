// deprecation_test.rb:71 `deprecated_associations_options = { invalid: true }` raises ArgumentError (valid keys
// are :mode and :backtrace). The options are a builder with those two settings, so another key is
// a method that does not exist.

use loco_orm::{DeprecatedAssociations, DeprecationMode};

fn bad() -> DeprecatedAssociations {
    DeprecatedAssociations::mode(DeprecationMode::Warn).invalid(true)
}

fn main() {}

// probe-expects: E0599