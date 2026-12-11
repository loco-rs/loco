// fragments_test.rb:30 `fragments + "Not a node"` raises ArgumentError. `Fragments` adds only
// another raw fragment (`RawCond`); a string is not one, so rustc rejects it.

use loco_orm::raw::{self, Fragments};

fn main() {
    let fragments = Fragments::new([raw::condition("foo")]);
    let _ = fragments + "Not a node";
}
