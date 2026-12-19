// nested_attributes_test.rb:204: `Class.new(Pirate) { accepts_nested_attributes_for :parrot; def parrot_attributes=(attrs) super(attrs.merge(color: "blue")) end }` defines a subclass with a generated setter overridden at run time. A model is a struct; `Pirate::accepts_nested_attributes_for` does not exist.

use loco_orm_conformance::ar::assoc::n2::*;
use loco_orm_conformance::prelude::*;

fn main() {
    Pirate::accepts_nested_attributes_for(Pirate::ship);
}
// probe-expects: E0599
