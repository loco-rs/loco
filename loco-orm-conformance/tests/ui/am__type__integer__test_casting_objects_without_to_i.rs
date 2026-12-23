// type/integer_test.rb:26 `type.cast(::Object.new)`: an object without `to_i` casts to nil.
// A type of the application's own converts to `AttributeInput` only through a `From` it writes itself.

use loco_orm::types::{AttributeType, IntegerAttr};

struct Object;

fn probe() {
    let _ = IntegerAttr::<i32>::cast(Object.into());
}

fn main() {}
// probe-expects: E0277
