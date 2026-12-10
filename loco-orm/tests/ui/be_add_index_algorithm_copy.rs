use loco_orm::migrate::prelude::*;

// Rails `add_index(.., algorithm: :copy)` raises ArgumentError; here there is no free-form
// `algorithm` option (only `.concurrently()`), so it does not compile.
fn up(s: &mut Schema) {
    s.add_index("people", "last_name").algorithm("copy");
}

fn main() {}
// probe-expects: E0599
