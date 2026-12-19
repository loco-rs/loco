// nested_attributes_test.rb:91: `ship.mark_for_destruction` / `ship._destroy` flag a record in memory. A stored record is a value with no pending-destroy flag; destroying is a nested `_destroy` entry or `destroy`.

use loco_orm_conformance::ar::assoc::n2::*;
use loco_orm_conformance::prelude::*;

fn main() {
    fn flag(ship: &Ship) -> bool {
        ship.marked_for_destruction()
    }
    let _ = flag;
}
// probe-expects: E0599
