// autosave_association_test.rb:161: `assert_no_difference_when_adding_callbacks_twice_for ..., :parrots` adds the autosave callbacks of the reflection a second time and counts the model's callback chain. Autosave is part of the relation type and has no callback chain to add to or count.

use loco_orm_conformance::ar::assoc::n2::*;
use loco_orm_conformance::prelude::*;

fn main() {
    let _ = Pirate::add_autosave_association_callbacks(Pirate::birds);
}

// probe-expects: E0599
