// attribute_methods_test.rb:270 `Topic.allocate.inspect` is `#<Topic not initialized>`: `allocate`
// makes a record whose attributes were never set. A Rust record is built with every one of its
// fields, so there is no `Topic` without attributes to inspect.

use loco_orm_conformance::models::Topic;

fn allocate() -> Topic {
    Topic {}
}

fn main() {}
