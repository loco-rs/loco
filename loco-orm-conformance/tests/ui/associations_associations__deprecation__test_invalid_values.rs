// deprecation_test.rb:94 `Deprecation.mode = :invalid` raises ArgumentError. The mode is a
// `DeprecationMode`: another value is a variant that does not exist.

use loco_orm::DeprecationMode;

fn bad() -> DeprecationMode {
    DeprecationMode::Invalid
}

fn main() {}

// probe-expects: E0599