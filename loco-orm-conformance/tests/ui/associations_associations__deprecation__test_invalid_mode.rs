// deprecation_test.rb:78 `{ mode: :invalid }` raises ArgumentError (valid modes are :warn, :raise, and
// :notify). The mode is a `DeprecationMode`: a fourth mode is a variant that does not exist.

use loco_orm::{DeprecatedAssociations, DeprecationMode};

fn bad() -> DeprecatedAssociations {
    DeprecatedAssociations::mode(DeprecationMode::Invalid)
}

fn main() {}

// probe-expects: E0599