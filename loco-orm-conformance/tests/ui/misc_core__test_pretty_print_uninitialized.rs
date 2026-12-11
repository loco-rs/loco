// core_test.rb:199 `PP.pp(Topic.allocate)` prints `#<Topic:0x.. not initialized>`: `allocate` makes a
// record whose attributes were never set. A Rust record is built with every one of its fields, so
// there is no `Topic` without attributes to print.

use loco_orm_conformance::models::Topic;

fn allocate() -> Topic {
    Topic {}
}

fn main() {}
