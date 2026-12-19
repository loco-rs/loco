// attributes_test.rb:383 `OverloadedType.attribute :foo, :unknown` raises ArgumentError at run
// time. An attribute's type is a Rust type, so a type that does not exist does not compile.

use loco_orm::types::Attr;

fn main() {
    let _ = Attr::<UnknownType>::cast("x");
}
// probe-expects: E0425
