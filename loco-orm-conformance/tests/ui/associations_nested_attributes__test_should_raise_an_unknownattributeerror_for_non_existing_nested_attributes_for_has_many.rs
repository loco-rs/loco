// nested_attributes_test.rb:647: `pirate.parrots_attributes = [{ peg_leg: true }]` raises `UnknownAttributeError` at run time. The params of a parrot are a struct with the parrot's columns; a field `peg_leg` does not exist, so it does not compile.

use loco_orm_conformance::ar::assoc::n2::*;
use loco_orm_conformance::prelude::*;

fn main() {
    let _ = ParrotParams {
        peg_leg: Some(true),
        ..Default::default()
    };
}
