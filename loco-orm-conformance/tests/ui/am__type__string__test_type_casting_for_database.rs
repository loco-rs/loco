// type/string_test.rb:15 `type.serialize(Object.new)`, `serialize([true])`, `serialize(a: :b)`: a value that is not text is handed back as it is.
// A string type writes a `String` and nothing else, so there is no such value to hand back.

use loco_orm::types::{AttributeType, StringAttr};

fn probe() {
    let _ = StringAttr::<0>::try_serialize(&vec![true]);
}

fn main() {}
// probe-expects: E0308
