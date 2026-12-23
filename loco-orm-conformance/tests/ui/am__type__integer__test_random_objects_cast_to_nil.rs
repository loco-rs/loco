// type/integer_test.rb:19 `type.cast([1, 2])`, `type.cast(1 => 2)`, `type.cast(1..2)`: an object that is not a number casts to nil.
// Only the kinds of value that a cast knows convert to `AttributeInput`; a list, a map and a range do not.

use loco_orm::cast::IntegerAttr;
use loco_orm::types::AttributeType;

fn probe() {
    let _ = IntegerAttr::<i32>::cast(vec![1, 2].into());
}

fn main() {}
// probe-expects: E0277
