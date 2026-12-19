// to_sql_test.rb:643 `UnaryOperation.new("!", attribute)` writes any operator before any node. An operator is a method of the expression's type: there is no way to name one by its text.

use loco_orm::prelude::*;
use loco_orm_conformance::arel::User;

fn main() {
    let _ = User::bool_.unary("!");
}
// probe-expects: E0599
