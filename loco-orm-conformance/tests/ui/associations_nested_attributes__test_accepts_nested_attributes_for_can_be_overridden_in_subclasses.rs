// nested_attributes_test.rb:217: `Pirate.accepts_nested_attributes_for(:parrot)` declares nested attributes at run time, again in a subclass. They are declared on the relation in the model definition; there is no run-time call.

use loco_orm_conformance::ar::assoc::n2::*;
use loco_orm_conformance::prelude::*;

fn main() {
    Pirate::accepts_nested_attributes_for(Pirate::ship);
}
// probe-expects: E0599
