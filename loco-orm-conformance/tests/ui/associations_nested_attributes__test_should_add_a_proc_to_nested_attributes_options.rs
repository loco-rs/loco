// nested_attributes_test.rb:32: `Pirate.nested_attributes_options[:birds][:reject_if]` reads the run-time options Hash of a class. The options are part of the relation type (`nested(reject_if = ..)`); no Hash exists to read.

use loco_orm_conformance::ar::assoc::n2::*;
use loco_orm_conformance::prelude::*;

fn main() {
    let _ = Pirate::nested_attributes_options();
}
// probe-expects: E0599
