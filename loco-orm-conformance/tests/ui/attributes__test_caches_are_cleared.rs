// attributes_test.rb:186 `klass.attribute :wibble, Type::Value.new` adds an attribute to a class after its columns were read, and
// the class clears its caches. A model's fields are its struct's: there is no runtime `attribute` declaration to add one.

use loco_orm::prelude::*;
use loco_orm_conformance::models::Topic;

fn main() {
    Topic::attribute("wibble");
}
