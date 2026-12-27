// A `reversible` block names its direction: operations go in `dir.up(..)` or
// `dir.down(..)`, never on `dir` itself.
use loco_orm::migrate::prelude::*;

fn change(s: &mut Schema) {
    s.reversible(|dir| {
        dir.execute("UPDATE horses SET name = 'x'");
    });
}

fn main() {
    let _ = change;
}
// probe-expects: E0599
