// autosave_association_test.rb:1203 `@pirate.mark_for_destruction; @pirate.reload; assert_not_predicate @pirate, :marked_for_destruction?` reads the in-memory flag a record carries after `mark_for_destruction`. A stored record has no such flag (a destroy is queued on the `Graph` and the record is never mutated), so `marked_for_destruction` does not exist on it.

use loco_orm_conformance::ar::assoc::n2::*;
use loco_orm_conformance::prelude::*;

fn main() {
    fn flagged(pirate: &Pirate) -> bool {
        pirate.marked_for_destruction()
    }
    let _ = flagged;
}

// probe-expects: E0599
