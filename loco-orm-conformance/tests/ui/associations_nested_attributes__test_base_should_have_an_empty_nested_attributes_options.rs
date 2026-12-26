// nested_attributes_test.rb:28: `ActiveRecord::Base.nested_attributes_options` is a class-level Hash that `accepts_nested_attributes_for` fills at run time. Nested attributes are declared on the relation (`nested(..)`) and read as constants of its type, so there is no registry to ask.

use loco_orm_conformance::ar::assoc::n2::*;
use loco_orm_conformance::prelude::*;

fn main() {
    let _ = Pirate::nested_attributes_options();
}
// probe-expects: E0599
