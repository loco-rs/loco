// type/value_test.rb:15 `Type::Value.new.as_json`: raises NoMethodError, for a type has no JSON.
// An attribute type is not `Serialize`, so writing one as JSON does not compile.

use loco_orm::cast::DateAttr;

fn probe() {
    let _ = serde_json::to_string(&DateAttr);
}

fn main() {}
// probe-expects: E0277
