// attributes_test.rb:295 `parent.attribute(:foo, Type::Value.new)` after `child.new` declares an attribute on a class that has
// subclasses already loaded. A model has no runtime `attribute` declaration; a field is a member of the struct.

use loco_orm::prelude::*;
use loco_orm_conformance::models::Topic;

fn main() {
    Topic::attribute("foo");
}
