// naming_test.rb:289 `ActiveModel::Name.new(Class.new)` raises `ArgumentError` for want of a name.
// The name is the argument: without it the call does not compile.

use loco_orm::naming::ModelName;

fn anonymous() -> ModelName {
    ModelName::new()
}

fn main() {}
// probe-expects: E0061
