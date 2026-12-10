use loco_orm::migrate::prelude::*;
// Rails `add_index(.., algorithm: :copy)` raises ArgumentError; here the only algorithm
// option is the typed flag `.concurrently()`, which takes no value, so a free-form
// algorithm string is a type error.
fn up(s: &mut Schema) {
    s.add_index("people", "last_name").concurrently("copy");
}
fn main() {}
// probe-expects: E0599
