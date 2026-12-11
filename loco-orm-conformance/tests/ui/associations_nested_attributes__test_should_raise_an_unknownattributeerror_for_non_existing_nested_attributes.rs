// nested_attributes_test.rb:73: `Pirate.new(ship_attributes: { sail: true })` raises `UnknownAttributeError` at run time. The params of a ship are a struct with the ship's columns; a field `sail` does not exist, so it does not compile.

use loco_orm_conformance::ar::assoc::n2::*;
use loco_orm_conformance::prelude::*;

fn main() {
    let _ = ShipParams {
        sail: Some(true),
        ..Default::default()
    };
}
